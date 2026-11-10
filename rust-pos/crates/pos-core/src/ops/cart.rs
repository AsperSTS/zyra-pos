//! Cotización de carritos, cálculo de descuentos y carritos pendientes locales (R3, R21, R22, R27, R58).

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{CoreError, Result};
use crate::money::{allocate, line_total, Cents, Milli};
use crate::queries::promotions::evaluate_line_promotions;
use crate::queries::stock::get_effective_price;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct QuoteDiscountInput {
    pub percent: Option<f64>,
    pub amount_cents: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct QuoteItemInput {
    pub product_id: Option<String>,
    pub code: Option<String>,
    pub name: Option<String>,
    pub qty_milli: i64,
    pub price_override_cents: Option<i64>,
    pub discount: Option<QuoteDiscountInput>,
    pub unit: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct QuoteCartInput {
    pub items: Vec<QuoteItemInput>,
    pub cart_discount: Option<QuoteDiscountInput>,
    #[serde(default)]
    pub customer_id: Option<String>,
}

pub fn calculate_discount(base: i64, d: &QuoteDiscountInput) -> Result<i64> {
    if let Some(pct) = d.percent {
        // La tasa llega como número desde la UI; se pasa a milésimas de punto
        // porcentual al instante (10.5 % = 10_500) y el dinero nunca usa flotantes.
        if !pct.is_finite() {
            return Err(CoreError::msg(
                "El porcentaje de descuento debe ser un número válido.",
            ));
        }
        let pct_milli = (pct * 1000.0).round() as i64;
        if pct_milli <= 0 || pct_milli >= 100_000 {
            return Err(CoreError::msg(
                "El porcentaje de descuento debe ser mayor a 0 y menor a 100.",
            ));
        }
        // Redondeo comercial mitad arriba (R3).
        let cents = (i128::from(base) * i128::from(pct_milli) + 50_000) / 100_000;
        i64::try_from(cents).map_err(|_| CoreError::msg("El descuento es demasiado grande."))
    } else if let Some(amt) = d.amount_cents {
        if amt <= 0 {
            return Err(CoreError::msg(
                "El monto de descuento debe ser mayor que cero.",
            ));
        }
        Ok(amt)
    } else {
        Ok(0)
    }
}

/// Reparte el descuento del carrito entre las líneas en proporción a su subtotal (sin perder centavos).
fn allocate_cart_discount(line_subtotals: &[i64], cart_disc: i64) -> Result<Vec<i64>> {
    if cart_disc <= 0 {
        return Ok(vec![0; line_subtotals.len()]);
    }
    let bases: Vec<Cents> = line_subtotals.iter().map(|&s| Cents(s)).collect();
    Ok(allocate(Cents(cart_disc), &bases)?
        .into_iter()
        .map(|c| c.0)
        .collect())
}

// R3, R21, R22, R58
pub fn quote_cart(conn: &Connection, input: &QuoteCartInput, now_ms: i64) -> Result<Value> {
    if input.items.is_empty() {
        return Err(CoreError::msg("El carrito está vacío."));
    }

    let mut lines = Vec::new();
    let mut line_subtotals = Vec::new();
    let mut gross_sum: i64 = 0;
    let mut line_disc_sum: i64 = 0;

    for item in &input.items {
        let (gross, line_disc, subtotal, line_val) =
            process_quote_item(conn, item, input.customer_id.as_deref(), now_ms)?;
        gross_sum += gross;
        line_disc_sum += line_disc;
        line_subtotals.push(subtotal);
        lines.push(line_val);
    }

    let cart_subtotal = gross_sum - line_disc_sum;
    let cart_disc = match &input.cart_discount {
        Some(d) => calculate_discount(cart_subtotal, d)?,
        None => 0,
    };

    if cart_disc >= cart_subtotal {
        return Err(CoreError::msg(
            "El descuento no puede superar el total del carrito.",
        ));
    }

    let allocated = allocate_cart_discount(&line_subtotals, cart_disc)?;

    let mut net_total: i64 = 0;
    for (idx, line) in lines.iter_mut().enumerate() {
        let net = line_subtotals[idx] - allocated[idx];
        // R21: validar después de allocate que cada línea cumpla line_gross - line_discount > 0
        if net <= 0 {
            return Err(CoreError::msg(
                "Un descuento no puede dejar una línea en cero o menos.",
            ));
        }
        net_total += net;
        line["cartDiscountAllocatedCents"] = json!(allocated[idx]);
        line["netCents"] = json!(net);
    }

    Ok(json!({
        "lines": lines,
        "grossCents": gross_sum,
        "lineDiscountCents": line_disc_sum,
        "cartDiscountCents": cart_disc,
        "totalDiscountCents": line_disc_sum + cart_disc,
        "subtotalCents": cart_subtotal,
        "totalCents": net_total,
    }))
}

/// ¿La unidad acepta cantidades con decimales? Si no está en la tabla de unidades, solo la pieza
/// pide enteros. Un error de la base se propaga: no se adivina.
pub(crate) fn unit_allows_fraction(conn: &Connection, unit: &str) -> Result<bool> {
    let known: Option<i64> = conn
        .query_row(
            "SELECT allow_fractional FROM units WHERE id = ?1 OR symbol = ?1",
            params![unit],
            |row| row.get(0),
        )
        .optional()?;
    Ok(known
        .map(|v| v != 0)
        .unwrap_or(unit != "PZA" && unit != "PIEZA"))
}

fn resolve_item_unit(conn: &Connection, item: &QuoteItemInput) -> Result<String> {
    let unit = match item.unit.as_deref() {
        Some(u) => u.trim().to_uppercase(),
        None => {
            if let Some(pid) = &item.product_id {
                conn.query_row(
                    "SELECT unit FROM products WHERE id = ?1",
                    params![pid],
                    |row| row.get::<_, String>(0),
                )
                .optional()?
                .unwrap_or_else(|| "PZA".to_string())
                .trim()
                .to_uppercase()
            } else {
                "PZA".to_string()
            }
        }
    };

    let allow_fractional = unit_allows_fraction(conn, &unit)?;

    if !allow_fractional && item.qty_milli % 1000 != 0 {
        return Err(CoreError::msg(format!(
            "La unidad {unit} no acepta decimales."
        )));
    }
    Ok(unit)
}

/// Descuento aplicado a una línea y, si ganó una promoción, cuál.
#[derive(Default)]
struct LineDiscount {
    cents: i64,
    promo_id: Option<String>,
    promo_name: Option<String>,
    promo_kind: Option<String>,
}

/// Descuento de la línea: el manual o el de la promoción que deje el precio más bajo (R71).
/// Devuelve el descuento y, si ganó una promoción, su id, nombre y tipo.
fn choose_line_discount(
    conn: &Connection,
    item: &QuoteItemInput,
    gross: i64,
    unit_price: i64,
    customer_id: Option<&str>,
    now_ms: i64,
) -> Result<LineDiscount> {
    let manual_disc = match &item.discount {
        Some(d) => calculate_discount(gross, d)?,
        None => 0,
    };
    let promo_res = evaluate_line_promotions(
        conn,
        item.product_id.as_deref(),
        item.qty_milli,
        unit_price,
        customer_id,
        now_ms,
    )?;
    Ok(match promo_res {
        Some(p) if p.discount_cents >= manual_disc => LineDiscount {
            cents: p.discount_cents,
            promo_id: Some(p.promo_id),
            promo_name: Some(p.promo_name),
            promo_kind: Some(p.promo_kind),
        },
        _ => LineDiscount {
            cents: manual_disc,
            ..Default::default()
        },
    })
}

fn process_quote_item(
    conn: &Connection,
    item: &QuoteItemInput,
    customer_id: Option<&str>,
    now_ms: i64,
) -> Result<(i64, i64, i64, Value)> {
    if item.qty_milli <= 0 {
        return Err(CoreError::msg("La cantidad debe ser mayor que cero."));
    }
    let unit = resolve_item_unit(conn, item)?;
    let unit_price = resolve_item_price(conn, item)?;
    let gross = line_total(Milli(item.qty_milli), Cents(unit_price))?.0;

    let LineDiscount {
        cents: line_disc,
        promo_id,
        promo_name,
        promo_kind,
    } = choose_line_discount(conn, item, gross, unit_price, customer_id, now_ms)?;

    if gross - line_disc <= 0 {
        return Err(CoreError::msg(
            "Un descuento no puede dejar una línea en cero o menos.",
        ));
    }

    let subtotal = gross - line_disc;
    let line_val = json!({
        "productId": item.product_id,
        "code": item.code,
        "name": item.name,
        "unit": unit,
        "qtyMilli": item.qty_milli,
        "unitPriceCents": unit_price,
        "grossCents": gross,
        "discountCents": line_disc,
        "subtotalCents": subtotal,
        "promoId": promo_id,
        "promoName": promo_name,
        "promoKind": promo_kind,
    });

    Ok((gross, line_disc, subtotal, line_val))
}

fn resolve_item_price(conn: &Connection, item: &QuoteItemInput) -> Result<i64> {
    let unit_price = match &item.product_id {
        Some(pid) => match item.price_override_cents {
            Some(ov) => ov,
            None => get_effective_price(conn, pid, None)?,
        },
        None => item
            .price_override_cents
            .ok_or_else(|| CoreError::msg("Falta el precio del artículo."))?,
    };

    if unit_price <= 0 {
        return Err(CoreError::msg(
            "El precio unitario debe ser mayor que cero.",
        ));
    }
    Ok(unit_price)
}

// R27: Carritos pendientes locales
pub fn save_pending_cart(
    conn: &Connection,
    cart_index: i64,
    name: &str,
    cart_json: &str,
    now_ms: i64,
) -> Result<()> {
    if !(0..=3).contains(&cart_index) {
        return Err(CoreError::msg(
            "Índice de carrito inválido (debe ser 0 a 3).",
        ));
    }
    conn.execute(
        "INSERT INTO pending_carts (cart_index, name, cart_json, updated_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(cart_index) DO UPDATE SET
             name = excluded.name,
             cart_json = excluded.cart_json,
             updated_at = excluded.updated_at",
        params![cart_index, name, cart_json, now_ms],
    )?;
    Ok(())
}

pub fn get_pending_cart(conn: &Connection, cart_index: i64) -> Result<Option<Value>> {
    let mut stmt = conn.prepare(
        "SELECT cart_index, name, cart_json, updated_at FROM pending_carts WHERE cart_index = ?1",
    )?;
    let mut rows = stmt.query_map(params![cart_index], |r| {
        let c_json: String = r.get(2)?;
        let parsed = serde_json::from_str::<Value>(&c_json).unwrap_or(json!({}));
        Ok(json!({
            "cartIndex": r.get::<_, i64>(0)?,
            "name": r.get::<_, String>(1)?,
            "cart": parsed,
            "updatedAt": r.get::<_, i64>(3)?,
        }))
    })?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}
