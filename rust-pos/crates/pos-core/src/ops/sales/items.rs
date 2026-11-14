//! Partidas de la venta: producto, precio vigente, descuentos y reparto del descuento del carrito.

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use uuid::Uuid;

use super::*;
use crate::auth::{self, Actor, Permission};
use crate::error::{CoreError, Result};
use crate::money::{allocate, line_total, Cents, Milli};
use crate::store::Store;

pub(super) struct PreparedItem {
    item: SaleItemInput,
    name: String,
    code: String,
    unit: String,
    cost: Option<i64>,
    list_price: i64,
    gross: i64,
    line_disc: i64,
    subtotal: i64,
    promo_id: Option<String>,
}

/// La unidad del producto debe aceptar la cantidad: las que no admiten fracciones piden enteros.
fn check_quantity_for_unit(store: &Store, unit: &str, qty_milli: i64) -> Result<String> {
    let u_norm = unit.trim().to_uppercase();
    let allow_fractional = crate::ops::cart::unit_allows_fraction(&store.conn, &u_norm)?;
    if !allow_fractional && qty_milli % 1000 != 0 {
        return Err(CoreError::msg(format!(
            "La unidad {u_norm} no acepta decimales."
        )));
    }
    Ok(u_norm)
}

/// R19, R25: precio de lista vigente; cobrar a otro precio exige permiso y motivo.
/// El precio especial de un cliente no es otro precio de lista: entra como promoción de la
/// línea (R71), igual que en la cotización, así que aquí se compara contra el precio regular.
fn list_price_checked(actor: &Actor, store: &Store, item: &SaleItemInput) -> Result<i64> {
    let list_price_cents = match item.product_id.as_deref() {
        Some(pid) => crate::queries::stock::get_effective_price(&store.conn, pid, None)?,
        None => item.unit_price_cents,
    };
    if item.unit_price_cents != list_price_cents {
        auth::require(actor, Permission::CambiarPrecio, store.clock.now_ms())?;
        let reason = item.price_override_reason.as_deref().unwrap_or("").trim();
        if reason.is_empty() {
            return Err(CoreError::msg(
                "Debe indicar el motivo del cambio de precio.",
            ));
        }
    }
    Ok(list_price_cents)
}

/// Descuento de la línea, con la misma regla que la cotización (R71): la promoción vigente
/// gana si descuenta lo mismo o más que el descuento manual, y entonces queda congelada en la
/// venta. Si la base falla, el error se propaga: no se cobra sin promoción en silencio.
fn line_discount(
    store: &Store,
    item: &SaleItemInput,
    customer_id: Option<&str>,
) -> Result<(i64, Option<String>)> {
    let manual = item.discount_cents.unwrap_or(0);
    let promo = crate::queries::promotions::evaluate_line_promotions(
        &store.conn,
        item.product_id.as_deref(),
        item.qty_milli,
        item.unit_price_cents,
        customer_id,
        store.clock.now_ms(),
    )?;
    Ok(match promo {
        Some(res) if res.discount_cents >= manual => (res.discount_cents, Some(res.promo_id)),
        _ => (manual, None),
    })
}

pub(super) fn prepare_sale_items(
    actor: &Actor,
    store: &Store,
    items: &[SaleItemInput],
    customer_id: Option<&str>,
) -> Result<(Vec<PreparedItem>, i64, i64)> {
    let mut prepared = Vec::new();
    let mut gross_sum: i64 = 0;
    let mut line_disc_sum: i64 = 0;

    for item in items {
        if item.qty_milli <= 0 {
            return Err(CoreError::msg("La cantidad debe ser mayor que cero."));
        }
        if item.unit_price_cents <= 0 {
            return Err(CoreError::msg("El precio no puede ser negativo o cero."));
        }

        let (name, code, unit, cost) = fetch_product_data(&store.conn, item)?;
        let unit = check_quantity_for_unit(store, &unit, item.qty_milli)?;
        let list_price = list_price_checked(actor, store, item)?;
        let gross = line_total(Milli(item.qty_milli), Cents(item.unit_price_cents))?.0;
        let (line_disc, promo_id) = line_discount(store, item, customer_id)?;

        if line_disc < 0 || (gross - line_disc) <= 0 {
            return Err(CoreError::msg(
                "Un descuento no puede dejar una línea en cero o menos.",
            ));
        }

        gross_sum += gross;
        line_disc_sum += line_disc;
        prepared.push(PreparedItem {
            item: item.clone(),
            name,
            code,
            unit,
            cost,
            list_price,
            gross,
            line_disc,
            subtotal: gross - line_disc,
            promo_id,
        });
    }
    Ok((prepared, gross_sum, line_disc_sum))
}

fn fetch_product_data(
    conn: &Connection,
    item: &SaleItemInput,
) -> Result<(String, String, String, Option<i64>)> {
    match item.product_id.as_deref() {
        Some(product_id) => {
            let found = conn
                .query_row(
                    "SELECT name, barcode, unit, cost_cents, active FROM products WHERE id = ?1",
                    params![product_id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get::<_, i64>(4)?,
                        ))
                    },
                )
                .optional()?;
            match found {
                Some((name, barcode, unit, cost, active)) => {
                    // R12: Rechazar productos inactivos
                    if active == 0 {
                        return Err(CoreError::msg(format!(
                            "El producto '{}' está inactivo y no se puede vender.",
                            name
                        )));
                    }
                    Ok((name, barcode, unit, cost))
                }
                None => Err(CoreError::msg("Uno de los productos ya no existe.")),
            }
        }
        None => Ok((
            item.name.clone().unwrap_or_else(|| "Producto".to_string()),
            item.code.clone().unwrap_or_default(),
            "PZA".to_string(),
            None,
        )),
    }
}

pub(super) fn apply_cart_discount(
    prepared: Vec<PreparedItem>,
    cart_discount: i64,
    _subtotal: i64,
) -> Result<Vec<Value>> {
    let line_subtotals: Vec<i64> = prepared.iter().map(|p| p.subtotal).collect();
    let distributed: Vec<i64> = if cart_discount > 0 {
        let bases: Vec<Cents> = line_subtotals.iter().map(|&s| Cents(s)).collect();
        let alloc_cents = allocate(Cents(cart_discount), &bases)?;
        alloc_cents.into_iter().map(|c| c.0).collect()
    } else {
        vec![0; prepared.len()]
    };

    let mut out = Vec::new();
    for (i, p) in prepared.into_iter().enumerate() {
        let disc = p.line_disc + distributed[i];
        let subtotal = p.gross - disc;
        // R21: validar después de allocate que cada línea cumpla line_gross - line_discount > 0
        if subtotal <= 0 {
            return Err(CoreError::msg(
                "Un descuento no puede dejar una línea en cero o menos.",
            ));
        }
        out.push(json!({
            "id": Uuid::now_v7().to_string(),
            "product_id": p.item.product_id,
            "code": p.code,
            "name": p.name,
            "unit": p.unit,
            "qty_milli": p.item.qty_milli,
            "list_price": p.list_price,
            "list_price_cents": p.list_price,
            "unit_price_cents": p.item.unit_price_cents,
            "unit_cost_cents": p.cost,
            "discount_cents": disc,
            "subtotal_cents": subtotal,
            "price_override_reason": p.item.price_override_reason,
            "promo_id": p.promo_id,
        }));
    }
    Ok(out)
}
