//! Operaciones sobre el catálogo de productos y stock.

use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::{self, Actor, Permission};
use crate::error::{CoreError, Result};
use crate::events::{EventKind, NewEvent};
use crate::store::Store;
use crate::text;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BarcodeInput {
    pub barcode: String,
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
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

pub fn upsert_product(actor: &Actor, store: &mut Store, input: ProductInput) -> Result<Value> {
    if input.name.trim().is_empty() {
        return Err(CoreError::msg("El producto necesita un nombre."));
    }
    if input.price_cents < 0 {
        return Err(CoreError::msg("El precio no puede ser negativo."));
    }

    let existing = input.id.as_deref().and_then(|id| {
        store
            .conn
            .query_row(
                "SELECT internal_code FROM products WHERE id = ?1",
                params![id],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()
            .ok()
            .flatten()
            .flatten()
    });

    // R47, R48: Alta rápida la puede hacer el cajero; editar producto requiere rol administrativo
    if existing.is_some() {
        auth::require(actor, Permission::EditarProducto)?;
    } else {
        auth::require(actor, Permission::AltaRapidaProducto)?;
    }

    let id = input.id.unwrap_or_else(|| Uuid::now_v7().to_string());
    let internal_code = input
        .internal_code
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
        .or(existing)
        .or_else(|| text::next_internal_code(&store.conn, &mut rand::rng()).ok());

    let raw_barcode = input
        .barcode
        .map(|b| text::normalize_barcode(&b))
        .filter(|b| !b.is_empty())
        .or_else(|| internal_code.clone())
        .unwrap_or_default();

    let barcodes: Vec<Value> = input
        .barcodes
        .unwrap_or_default()
        .into_iter()
        .map(|b| {
            let norm = text::normalize_barcode(&b.barcode);
            json!({"barcode": norm, "label": b.label})
        })
        .filter(|b| !b["barcode"].as_str().unwrap_or("").is_empty())
        .collect();

    let clean_name = text::upper(&input.name);
    let s_name = text::search_key(&input.name);

    let initial = input.initial_stock_milli.unwrap_or(0);
    let product = json!({
        "id": id,
        "barcode": raw_barcode,
        "internal_code": internal_code,
        "name": clean_name,
        "search_name": s_name,
        "category": input.category.map(|c| text::upper(&c)).unwrap_or_default(),
        "price_cents": input.price_cents,
        "cost_cents": input.cost_cents,
        "unit": input.unit.unwrap_or_else(|| "PIEZA".to_string()),
        "stock_min_milli": input.stock_min_milli.unwrap_or(5000),
        "active": input.active.unwrap_or(true),
        "sat_key": input.sat_key,
        "sat_unit": input.sat_unit,
    });

    let mut events = vec![NewEvent {
        kind: EventKind::ProductUpsert.into(),
        payload: json!({"product": product, "barcodes": barcodes}),
    }];

    if initial > 0 {
        events.push(NewEvent {
            kind: EventKind::StockReceived.into(),
            payload: json!({
                "product_id": id,
                "delta_milli": initial,
                "reason": "inicial",
                "note": "Stock inicial",
            }),
        });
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
    auth::require(actor, Permission::EntradaStock)?;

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
            payload: json!({
                "product_id": product_id,
                "delta_milli": delta_milli,
                "reason": reason,
                "note": note,
            }),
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
    auth::require(actor, Permission::EditarProducto)?;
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
        json!({
            "product_id": product_id,
            "barcode": norm,
            "label": label,
        }),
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
    auth::require(actor, Permission::EditarProducto)?;
    let norm = text::normalize_barcode(barcode);
    let new_ev = NewEvent::new(
        EventKind::ProductBarcodeRemoved.as_str(),
        json!({
            "product_id": product_id,
            "barcode": norm,
        }),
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
    auth::require(actor, Permission::EditarProducto)?;
    let norm = text::normalize_barcode(barcode);
    let new_ev = NewEvent::new(
        EventKind::CodeConflictResolved.as_str(),
        json!({
            "barcode": norm,
            "chosen_product_id": chosen_product_id,
            "resolved_by": actor.user_id,
        }),
    );
    store.emit_batch(Some(&actor.user_id), vec![new_ev])?;
    Ok(json!({"ok": true}))
}
