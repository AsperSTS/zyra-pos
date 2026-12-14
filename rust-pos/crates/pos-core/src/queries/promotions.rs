//! Consultas y evaluación de promociones (R71).

use rusqlite::{params, Connection};
use serde_json::Value;

use crate::dto::promotions::{CustomerSpecialPriceItem, LinePromotionResult, PromotionItem};
use crate::error::Result;
use crate::money::{line_total, Cents, Milli};

pub fn list_promotions(conn: &Connection, now_ms: i64) -> Result<Vec<PromotionItem>> {
    let now = now_ms;
    let mut stmt = conn.prepare(
        "SELECT p.id, p.name, p.kind, p.rule_payload, p.start_at, p.end_at,
                pe.ended_at, p.created_at
         FROM promotions p
         LEFT JOIN promotion_ends pe ON pe.promo_id = p.id
         WHERE NOT EXISTS (SELECT 1 FROM promotion_deletes pd WHERE pd.promo_id = p.id)
         ORDER BY p.created_at DESC",
    )?;

    let rows = stmt.query_map([], |row| {
        let id: String = row.get(0)?;
        let name: String = row.get(1)?;
        let kind: String = row.get(2)?;
        let rule_str: String = row.get(3)?;
        let start_at: Option<i64> = row.get(4)?;
        let end_at: Option<i64> = row.get(5)?;
        let ended_at: Option<i64> = row.get(6)?;
        let created_at: i64 = row.get(7)?;

        let is_active = ended_at.is_none()
            && start_at.is_none_or(|s| s <= now)
            && end_at.is_none_or(|e| e >= now);

        let rule_payload =
            serde_json::from_str::<Value>(&rule_str).unwrap_or(serde_json::json!({}));

        Ok((
            id,
            name,
            kind,
            rule_payload,
            start_at,
            end_at,
            ended_at,
            is_active,
            created_at,
        ))
    })?;

    let mut out = Vec::new();
    for r in rows {
        let (id, name, kind, rule_payload, start_at, end_at, ended_at, is_active, created_at) = r?;
        let product_ids = get_promotion_products(conn, &id)?;
        out.push(PromotionItem {
            id,
            name,
            kind,
            rule_payload,
            start_at,
            end_at,
            ended_at,
            is_active,
            created_at,
            product_ids,
        });
    }

    Ok(out)
}

fn get_promotion_products(conn: &Connection, promo_id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT product_id FROM promotion_products WHERE promo_id = ?1")?;
    let rows = stmt.query_map(params![promo_id], |row| row.get(0))?;
    let mut pids = Vec::new();
    for pid in rows {
        pids.push(pid?);
    }
    Ok(pids)
}

pub fn get_customer_special_price(
    conn: &Connection,
    customer_id: &str,
    product_id: &str,
) -> Result<Option<CustomerSpecialPriceItem>> {
    let mut stmt = conn.prepare(
        "SELECT customer_id, product_id, special_price_cents, created_at
         FROM customer_special_prices
         WHERE customer_id = ?1 AND product_id = ?2
         ORDER BY created_at DESC
         LIMIT 1",
    )?;

    let mut rows = stmt.query_map(params![customer_id, product_id], |row| {
        Ok(CustomerSpecialPriceItem {
            customer_id: row.get(0)?,
            product_id: row.get(1)?,
            special_price_cents: row.get(2)?,
            created_at: row.get(3)?,
        })
    })?;

    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn evaluate_line_promotions(
    conn: &Connection,
    product_id: Option<&str>,
    qty_milli: i64,
    regular_unit_price: i64,
    customer_id: Option<&str>,
    now: i64,
) -> Result<Option<LinePromotionResult>> {
    if qty_milli <= 0 || regular_unit_price <= 0 {
        return Ok(None);
    }
    let pid = match product_id {
        Some(p) if !p.trim().is_empty() => p,
        _ => return Ok(None),
    };

    let gross = line_total(Milli(qty_milli), Cents(regular_unit_price))?.0;
    let mut candidates: Vec<LinePromotionResult> = Vec::new();

    // 1. Precio especial por cliente en customer_special_prices
    if let Some(cid) = customer_id {
        if let Some(sp) = get_customer_special_price(conn, cid, pid)? {
            if sp.special_price_cents < regular_unit_price && sp.special_price_cents > 0 {
                let subtotal = line_total(Milli(qty_milli), Cents(sp.special_price_cents))?.0;
                let disc = gross - subtotal;
                if disc > 0 && gross - disc > 0 {
                    candidates.push(LinePromotionResult {
                        promo_id: format!("cust_special:{cid}"),
                        promo_name: "Precio de cliente".to_string(),
                        promo_kind: "customer_price".to_string(),
                        discount_cents: disc,
                        net_unit_price_cents: sp.special_price_cents,
                    });
                }
            }
        }
    }

    // 2. Promociones activas registradas
    evaluate_active_promotions(
        conn,
        pid,
        qty_milli,
        regular_unit_price,
        gross,
        customer_id,
        now,
        &mut candidates,
    )?;

    // R71: Elige la que deja el precio más bajo (mayor descuento)
    candidates.sort_by_key(|b| std::cmp::Reverse(b.discount_cents));
    Ok(candidates.into_iter().next())
}

#[allow(clippy::too_many_arguments)]
fn evaluate_active_promotions(
    conn: &Connection,
    product_id: &str,
    qty_milli: i64,
    unit_price: i64,
    gross: i64,
    customer_id: Option<&str>,
    now: i64,
    candidates: &mut Vec<LinePromotionResult>,
) -> Result<()> {
    let mut stmt = conn.prepare(
        "SELECT p.id, p.name, p.kind, p.rule_payload
         FROM promotions p
         WHERE NOT EXISTS (SELECT 1 FROM promotion_ends pe WHERE pe.promo_id = p.id)
           AND NOT EXISTS (SELECT 1 FROM promotion_deletes pd WHERE pd.promo_id = p.id)
           AND (p.start_at IS NULL OR p.start_at <= ?1)
           AND (p.end_at IS NULL OR p.end_at >= ?1)
           AND (
               EXISTS (SELECT 1 FROM promotion_products pp WHERE pp.promo_id = p.id AND pp.product_id = ?2)
               OR NOT EXISTS (SELECT 1 FROM promotion_products pp2 WHERE pp2.promo_id = p.id)
           )",
    )?;

    let rows = stmt.query_map(params![now, product_id], |row| {
        let id: String = row.get(0)?;
        let name: String = row.get(1)?;
        let kind: String = row.get(2)?;
        let rule_str: String = row.get(3)?;
        Ok((id, name, kind, rule_str))
    })?;

    for r in rows {
        let (id, name, kind, rule_str) = r?;
        let rule: Value = serde_json::from_str(&rule_str).unwrap_or(serde_json::json!({}));
        if let Some(res) = evaluate_single_promo(
            &id,
            &name,
            &kind,
            &rule,
            qty_milli,
            unit_price,
            gross,
            customer_id,
        ) {
            candidates.push(res);
        }
    }

    Ok(())
}

/// Descuento de una línea y el precio unitario neto que resulta.
type LineDiscount = (i64, i64);

/// Una línea cuenta para la promoción solo si el descuento es positivo y no la deja en cero.
fn valid_discount(gross: i64, discount: i64, net_unit: i64) -> Option<LineDiscount> {
    (discount > 0 && gross - discount > 0).then_some((discount, net_unit))
}

/// 2×1, 3×2, N por M: las piezas "gratis" de cada grupo completo.
fn n_por_m_discount(
    rule: &Value,
    qty_milli: i64,
    unit_price: i64,
    gross: i64,
) -> Option<LineDiscount> {
    let buy = rule
        .get("buy")
        .or_else(|| rule.get("buy_qty"))
        .and_then(Value::as_i64)?;
    let pay = rule
        .get("pay")
        .or_else(|| rule.get("pay_qty"))
        .and_then(Value::as_i64)?;
    if buy <= pay || pay < 1 {
        return None;
    }
    let free_units = (qty_milli / 1000) / buy * (buy - pay);
    let discount = free_units * unit_price;
    let net_unit = if discount > 0 && gross - discount > 0 {
        (gross - discount) * 1000 / qty_milli
    } else {
        0
    };
    valid_discount(gross, discount, net_unit)
}

/// Mayoreo: precio unitario menor a partir de cierta cantidad.
fn wholesale_discount(
    rule: &Value,
    qty_milli: i64,
    unit_price: i64,
    gross: i64,
) -> Option<LineDiscount> {
    let min_qty_milli = rule
        .get("min_qty_milli")
        .or_else(|| rule.get("min_qty"))
        .and_then(Value::as_i64)?;
    let price = rule
        .get("wholesale_price_cents")
        .or_else(|| rule.get("unit_price_cents"))
        .and_then(Value::as_i64)?;
    if qty_milli < min_qty_milli || price >= unit_price || price <= 0 {
        return None;
    }
    let subtotal = line_total(Milli(qty_milli), Cents(price)).ok()?.0;
    valid_discount(gross, gross - subtotal, price)
}

/// Precio especial de un cliente: solo vale para ese cliente y si es menor al de lista.
fn customer_price_discount(
    rule: &Value,
    qty_milli: i64,
    unit_price: i64,
    gross: i64,
    customer_id: Option<&str>,
) -> Option<LineDiscount> {
    let cid = rule.get("customer_id").and_then(Value::as_str)?;
    if Some(cid) != customer_id {
        return None;
    }
    let price = rule.get("special_price_cents").and_then(Value::as_i64)?;
    if price >= unit_price || price <= 0 {
        return None;
    }
    let subtotal = line_total(Milli(qty_milli), Cents(price)).ok()?.0;
    valid_discount(gross, gross - subtotal, price)
}

#[allow(clippy::too_many_arguments)]
fn evaluate_single_promo(
    id: &str,
    name: &str,
    kind: &str,
    rule: &Value,
    qty_milli: i64,
    unit_price: i64,
    gross: i64,
    customer_id: Option<&str>,
) -> Option<LinePromotionResult> {
    let (discount_cents, net_unit_price_cents) = match kind {
        "n_por_m" => n_por_m_discount(rule, qty_milli, unit_price, gross),
        "wholesale" | "mayoreo" => wholesale_discount(rule, qty_milli, unit_price, gross),
        "customer_price" | "precio_cliente" => {
            customer_price_discount(rule, qty_milli, unit_price, gross, customer_id)
        }
        _ => None,
    }?;
    Some(LinePromotionResult {
        promo_id: id.to_string(),
        promo_name: name.to_string(),
        promo_kind: kind.to_string(),
        discount_cents,
        net_unit_price_cents,
    })
}
