//! Proyección de pedidos y apartados (R68–R70).
//!
//! Cada evento se proyecta con `INSERT OR IGNORE` a su respectiva tabla.
//! Idempotente y conmutativo; sin `UPDATE`.

use rusqlite::{params, Connection};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::model::Event;

/// Renglones del pedido; acepta los nombres de campo viejos y nuevos (`qty`/`qty_milli`, etc.).
fn insert_order_items(conn: &Connection, order_id: &str, p: &Value) -> Result<()> {
    let Some(items) = p.get("items").and_then(Value::as_array) else {
        return Ok(());
    };
    for (idx, item) in items.iter().enumerate() {
        let item_id = item
            .get("item_id")
            .and_then(Value::as_str)
            .map(String::from)
            .unwrap_or_else(|| format!("{}:item:{}", order_id, idx));
        let product_id = item.get("product_id").and_then(Value::as_str);
        let name = item.get("name").and_then(Value::as_str).unwrap_or("");
        let int = |keys: [&str; 2]| {
            keys.iter()
                .find_map(|k| item.get(*k))
                .and_then(Value::as_i64)
                .unwrap_or(0)
        };
        conn.execute(
            "INSERT OR IGNORE INTO order_items
                (id, order_id, product_id, name, qty_milli, unit_price_cents, subtotal_cents)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                item_id,
                order_id,
                product_id,
                name,
                int(["qty", "qty_milli"]),
                int(["unit_price", "unit_price_cents"]),
                int(["subtotal", "subtotal_cents"]),
            ],
        )?;
    }
    Ok(())
}

pub fn apply_order_created(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let order_id = p
        .get("order_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta order_id en order.created"))?;
    let kind = p.get("kind").and_then(Value::as_str).unwrap_or("layaway");
    let customer_id = p.get("customer_id").and_then(Value::as_str).unwrap_or("");
    let total_cents = p.get("total_cents").and_then(Value::as_i64).unwrap_or(0);
    let initial_deposit_cents = p.get("deposit_cents").and_then(Value::as_i64).unwrap_or(0);
    let due_date = p.get("due_date").and_then(Value::as_i64);
    let note = p.get("note").and_then(Value::as_str).unwrap_or("");

    conn.execute(
        "INSERT OR IGNORE INTO orders
            (id, kind, customer_id, total_cents, initial_deposit_cents, due_date, note, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            order_id,
            kind,
            customer_id,
            total_cents,
            initial_deposit_cents,
            due_date,
            note,
            event.created_at,
            event.device_id,
        ],
    )?;

    insert_order_items(conn, order_id, p)?;
    Ok(())
}

pub fn apply_order_deposit_added(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let order_id = p
        .get("order_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta order_id en order.deposit_added"))?;
    let deposit_id = p
        .get("deposit_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta deposit_id en order.deposit_added"))?;
    let amount_cents = p.get("amount_cents").and_then(Value::as_i64).unwrap_or(0);
    let method = p
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("efectivo");
    let note = p.get("note").and_then(Value::as_str).unwrap_or("");

    conn.execute(
        "INSERT OR IGNORE INTO order_deposits
            (id, order_id, amount_cents, method, note, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            deposit_id,
            order_id,
            amount_cents,
            method,
            note,
            event.created_at,
            event.device_id,
        ],
    )?;
    Ok(())
}

pub fn apply_order_ready(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let order_id = p
        .get("order_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta order_id en order.ready"))?;
    let ready_at = p
        .get("ready_at")
        .and_then(Value::as_i64)
        .unwrap_or(event.created_at);
    let note = p.get("note").and_then(Value::as_str).unwrap_or("");

    conn.execute(
        "INSERT OR IGNORE INTO order_ready
            (order_id, ready_at, note, device_id)
         VALUES (?1, ?2, ?3, ?4)",
        params![order_id, ready_at, note, event.device_id],
    )?;
    Ok(())
}

pub fn apply_order_delivered(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let order_id = p
        .get("order_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta order_id en order.delivered"))?;
    let delivered_at = p
        .get("delivered_at")
        .and_then(Value::as_i64)
        .unwrap_or(event.created_at);
    let sale_id = p.get("sale_id").and_then(Value::as_str);
    let note = p.get("note").and_then(Value::as_str).unwrap_or("");

    conn.execute(
        "INSERT OR IGNORE INTO order_deliveries
            (order_id, delivered_at, sale_id, note, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![order_id, delivered_at, sale_id, note, event.device_id],
    )?;
    Ok(())
}

pub fn apply_order_cancelled(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let order_id = p
        .get("order_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta order_id en order.cancelled"))?;
    let cancelled_at = p
        .get("cancelled_at")
        .and_then(Value::as_i64)
        .unwrap_or(event.created_at);
    let reason = p.get("reason").and_then(Value::as_str).unwrap_or("");
    let refund_amount_cents = p
        .get("refund_amount_cents")
        .and_then(Value::as_i64)
        .unwrap_or(0);

    conn.execute(
        "INSERT OR IGNORE INTO order_cancellations
            (order_id, cancelled_at, reason, refund_amount_cents, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            order_id,
            cancelled_at,
            reason,
            refund_amount_cents,
            event.device_id,
        ],
    )?;
    Ok(())
}
