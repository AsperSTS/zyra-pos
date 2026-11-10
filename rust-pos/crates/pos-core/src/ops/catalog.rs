//! Operaciones sobre el catálogo de productos y stock.

use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::{self, Actor, Permission};
use crate::error::{CoreError, Result};
use crate::events::payloads::{
    CodeConflictResolvedPayload, ProductBarcodeAddedPayload, ProductBarcodeItemPayload,
    ProductBarcodeRemovedPayload, ProductUpsertPayload, ProductUpsertProductPayload,
    StockReceivedPayload,
};
use crate::events::{EventKind, NewEvent};
use crate::money::{Cents, Milli};
use crate::store::Store;
use crate::text;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct BarcodeInput {
    pub barcode: String,
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ProductInput {
    pub id: Option<String>,
    pub barcode: Option<String>,
    pub internal_code: Option<String>,
    pub name: String,
    pub category: Option<String>,
    pub price_cents: i64,
    pub cost_cents: Option<i64>,
    pub unit: Option<String>,
    pub stock_min_milli: Option<i64>,
    pub active: Option<bool>,
    pub barcodes: Option<Vec<BarcodeInput>>,
    pub initial_stock_milli: Option<i64>,
    pub sat_key: Option<String>,
    pub sat_unit: Option<String>,
}

/// Si el producto ya existe devuelve `Some(código interno)`; si es nuevo, `None`.
/// El código interno puede faltar en productos importados, por eso se distingue "no existe" de "sin código".
fn find_existing(store: &Store, id: Option<&str>) -> Result<Option<Option<String>>> {
    let Some(id) = id else {
        return Ok(None);
    };
    Ok(store
        .conn
        .query_row(
            "SELECT internal_code FROM products WHERE id = ?1",
            params![id],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()?)
}

/// Códigos de barras alternos ya normalizados (R8), sin los vacíos.
fn alternate_barcodes(barcodes: Option<Vec<BarcodeInput>>) -> Vec<ProductBarcodeItemPayload> {
    barcodes
        .unwrap_or_default()
        .into_iter()
        .map(|b| {
            let norm = text::normalize_barcode(&b.barcode);
            ProductBarcodeItemPayload {
                barcode: norm,
                label: if b.label.trim().is_empty() {
                    None
                } else {
                    Some(b.label)
                },
            }
        })
        .filter(|b| !b.barcode.is_empty())
        .collect()
}

/// Código interno (el escrito, el que ya tenía o uno nuevo) y código de barras (el escrito o el interno).
fn resolve_codes(
    store: &Store,
    internal_code: Option<String>,
    barcode: Option<String>,
    existing_code: Option<String>,
) -> (Option<String>, String) {
    let internal_code = internal_code
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
        .or(existing_code)
        .or_else(|| text::next_internal_code(&store.conn, &mut rand::rng()).ok());
    let raw_barcode = barcode
        .map(|b| text::normalize_barcode(&b))
        .filter(|b| !b.is_empty())
        .or_else(|| internal_code.clone())
        .unwrap_or_default();
    (internal_code, raw_barcode)
}

/// Entrada de stock inicial que acompaña al alta del producto.
fn initial_stock_event(product_id: &str, qty_milli: i64) -> Result<NewEvent> {
    Ok(NewEvent {
        kind: EventKind::StockReceived.into(),
        payload: serde_json::to_value(StockReceivedPayload {
            move_id: None,
            product_id: product_id.to_string(),
            qty_milli: Milli(qty_milli),
            unit_cost_cents: None,
            supplier: None,
            reference: None,
            note: Some("Stock inicial".to_string()),
            reason: "inicial".to_string(),
        })?,
    })
}

pub fn upsert_product(actor: &Actor, store: &mut Store, input: ProductInput) -> Result<Value> {
    if input.name.trim().is_empty() {
        return Err(CoreError::msg("El producto necesita un nombre."));
    }
    if input.price_cents < 0 {
        return Err(CoreError::msg("El precio no puede ser negativo."));
    }

    // R47, R48: Alta rápida la puede hacer el cajero; editar producto requiere rol administrativo
    let existing = find_existing(store, input.id.as_deref())?;
    let permission = if existing.is_some() {
        Permission::EditarProducto
    } else {
        Permission::AltaRapidaProducto
    };
    auth::require(actor, permission, store.clock.now_ms())?;

    let id = input.id.unwrap_or_else(|| Uuid::now_v7().to_string());
    let (internal_code, raw_barcode) = resolve_codes(
        store,
        input.internal_code,
        input.barcode,
        existing.flatten(),
    );

    let product_payload = ProductUpsertProductPayload {
        id: id.clone(),
        barcode: raw_barcode,
        internal_code,
        name: text::upper(&input.name),
        search_name: text::search_key(&input.name),
        category: input.category.map(|c| text::upper(&c)).unwrap_or_default(),
        price_cents: Cents(input.price_cents),
        cost_cents: input.cost_cents.map(Cents),
        unit: input.unit.unwrap_or_else(|| "PIEZA".to_string()),
        stock_min_milli: Milli(input.stock_min_milli.unwrap_or(5000)),
        active: input.active.unwrap_or(true),
        sat_key: input.sat_key,
        sat_unit: input.sat_unit,
    };

    let mut events = vec![NewEvent {
        kind: EventKind::ProductUpsert.into(),
        payload: serde_json::to_value(ProductUpsertPayload {
            product: product_payload,
            barcodes: alternate_barcodes(input.barcodes),
        })?,
    }];
    let initial = input.initial_stock_milli.unwrap_or(0);
    if initial > 0 {
        events.push(initial_stock_event(&id, initial)?);
    }

    store.emit_batch(Some(&actor.user_id), events)?;
    Ok(json!({"id": id}))
}

pub fn add_stock(
    actor: &Actor,
    store: &mut Store,
    product_id: &str,
    delta_milli: i64,
    reason: &str,
    note: &str,
) -> Result<Value> {
    // R47, R48, R60: Entrada de stock es administrativa y riesgosa
    auth::require(actor, Permission::EntradaStock, store.clock.now_ms())?;

    if delta_milli == 0 {
        return Err(CoreError::msg("La cantidad debe ser distinta de cero."));
    }
    let exists: i64 = store.conn.query_row(
        "SELECT COUNT(*) FROM products WHERE id = ?1",
        params![product_id],
        |row| row.get(0),
    )?;
    if exists == 0 {
        return Err(CoreError::msg("El producto no existe."));
    }

    store.emit_batch(
        Some(&actor.user_id),
        vec![NewEvent {
            kind: EventKind::StockReceived.into(),
            payload: serde_json::to_value(StockReceivedPayload {
                move_id: Some(format!("sm_{}", uuid::Uuid::now_v7())),
                product_id: product_id.to_string(),
                qty_milli: Milli(delta_milli),
                unit_cost_cents: None,
                supplier: None,
                reference: None,
                note: if note.trim().is_empty() {
                    None
                } else {
                    Some(note.to_string())
                },
                reason: reason.to_string(),
            })?,
        }],
    )?;

    Ok(json!({"ok": true}))
}

pub fn add_barcode(
    actor: &Actor,
    store: &mut Store,
    product_id: &str,
    barcode: &str,
    label: &str,
) -> Result<Value> {
    auth::require(actor, Permission::EditarProducto, store.clock.now_ms())?;
    let norm = text::normalize_barcode(barcode);
    if norm.is_empty() {
        return Err(CoreError::msg("El código de barras no puede estar vacío."));
    }

    let (main_code, already_in_barcodes): (String, bool) = store
        .conn
        .query_row(
            "SELECT barcode, EXISTS(SELECT 1 FROM product_barcodes WHERE product_id = ?1 AND barcode = ?2)
             FROM products WHERE id = ?1",
            params![product_id, norm],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| CoreError::msg("El producto no existe."))?;

    if main_code == norm {
        return Err(CoreError::msg(
            "El código ya es el código principal del producto.",
        ));
    }
    if already_in_barcodes {
        return Err(CoreError::msg(
            "El código ya está en la lista de códigos alternos.",
        ));
    }

    let new_ev = NewEvent::new(
        EventKind::ProductBarcodeAdded.as_str(),
        serde_json::to_value(ProductBarcodeAddedPayload {
            product_id: product_id.to_string(),
            barcode: norm,
            label: if label.trim().is_empty() {
                None
            } else {
                Some(label.to_string())
            },
        })?,
    );
    store.emit_batch(Some(&actor.user_id), vec![new_ev])?;
    Ok(json!({"ok": true}))
}

pub fn remove_barcode(
    actor: &Actor,
    store: &mut Store,
    product_id: &str,
    barcode: &str,
) -> Result<Value> {
    auth::require(actor, Permission::EditarProducto, store.clock.now_ms())?;
    let norm = text::normalize_barcode(barcode);
    let new_ev = NewEvent::new(
        EventKind::ProductBarcodeRemoved.as_str(),
        serde_json::to_value(ProductBarcodeRemovedPayload {
            product_id: product_id.to_string(),
            barcode: norm,
        })?,
    );
    store.emit_batch(Some(&actor.user_id), vec![new_ev])?;
    Ok(json!({"ok": true}))
}

pub fn resolve_code_conflict(
    actor: &Actor,
    store: &mut Store,
    barcode: &str,
    chosen_product_id: &str,
) -> Result<Value> {
    auth::require(actor, Permission::EditarProducto, store.clock.now_ms())?;
    let norm = text::normalize_barcode(barcode);
    let conflict_id = format!("cc_{}", Uuid::now_v7());
    let new_ev = NewEvent::new(
        EventKind::CodeConflictResolved.as_str(),
        serde_json::to_value(CodeConflictResolvedPayload {
            conflict_id,
            barcode: norm,
            chosen_product_id: chosen_product_id.to_string(),
            resolved_by: actor.user_id.clone(),
            reassigned_code: None,
        })?,
    );
    store.emit_batch(Some(&actor.user_id), vec![new_ev])?;
    Ok(json!({"ok": true}))
}
