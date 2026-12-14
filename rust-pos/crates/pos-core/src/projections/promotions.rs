//! Proyecciones del dominio de promociones (R71).
//!
//! Cada evento se proyecta con `INSERT OR IGNORE` a su respectiva tabla.
//! Idempotente y conmutativo; sin `UPDATE`.

use rusqlite::{params, Connection};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::model::Event;

pub fn apply_promo_created(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let promo_id = p
        .get("promo_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta promo_id en promo.created"))?;
    let name = p.get("name").and_then(Value::as_str).unwrap_or("");
    let kind = p.get("kind").and_then(Value::as_str).unwrap_or("n_por_m");
    let rule_payload = p
        .get("rule_payload")
        .map(|v| v.to_string())
        .unwrap_or_else(|| "{}".to_string());
    let start_at = p.get("start_at").and_then(Value::as_i64);
    let end_at = p.get("end_at").and_then(Value::as_i64);

    conn.execute(
        "INSERT OR IGNORE INTO promotions
            (id, name, kind, rule_payload, start_at, end_at, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            promo_id,
            name,
            kind,
            rule_payload,
            start_at,
            end_at,
            event.created_at,
            event.device_id,
        ],
    )?;

    if let Some(rule_val) = p.get("rule_payload") {
        if let Some(products) = rule_val.get("product_ids").and_then(Value::as_array) {
            for prod in products {
                if let Some(pid) = prod.as_str() {
                    conn.execute(
                        "INSERT OR IGNORE INTO promotion_products (promo_id, product_id)
                         VALUES (?1, ?2)",
                        params![promo_id, pid],
                    )?;
                }
            }
        }
    }

    Ok(())
}

pub fn apply_promo_updated(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let promo_id = p
        .get("promo_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta promo_id en promo.updated"))?;
    let fields = p
        .get("fields")
        .map(|v| v.to_string())
        .unwrap_or_else(|| "{}".to_string());

    conn.execute(
        "INSERT OR IGNORE INTO promotion_updates
            (event_id, promo_id, fields, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            event.id,
            promo_id,
            fields,
            event.created_at,
            event.device_id
        ],
    )?;

    Ok(())
}

pub fn apply_promo_ended(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let promo_id = p
        .get("promo_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta promo_id en promo.ended"))?;
    let ended_at = p
        .get("ended_at")
        .and_then(Value::as_i64)
        .unwrap_or(event.created_at);
    let reason = p.get("reason").and_then(Value::as_str).unwrap_or("");

    conn.execute(
        "INSERT OR IGNORE INTO promotion_ends
            (promo_id, ended_at, reason, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            promo_id,
            ended_at,
            reason,
            event.created_at,
            event.device_id
        ],
    )?;

    Ok(())
}

pub fn apply_promo_deleted(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let promo_id = p
        .get("promo_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta promo_id en promo.deleted"))?;
    let deleted_at = p
        .get("deleted_at")
        .and_then(Value::as_i64)
        .unwrap_or(event.created_at);

    conn.execute(
        "INSERT OR IGNORE INTO promotion_deletes
            (promo_id, deleted_at, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4)",
        params![promo_id, deleted_at, event.created_at, event.device_id],
    )?;

    Ok(())
}

pub fn apply_customer_price_set(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let customer_id = p
        .get("customer_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta customer_id en customer.price_set"))?;
    let product_id = p
        .get("product_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta product_id en customer.price_set"))?;
    let special_price_cents = p
        .get("special_price_cents")
        .and_then(Value::as_i64)
        .unwrap_or(0);

    conn.execute(
        "INSERT OR IGNORE INTO customer_special_prices
            (event_id, customer_id, product_id, special_price_cents, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            event.id,
            customer_id,
            product_id,
            special_price_cents,
            event.created_at,
            event.device_id
        ],
    )?;

    Ok(())
}
