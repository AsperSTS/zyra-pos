//! Proyección de movimientos de inventario (`stock_moves`) y precios (R13, R14, R17).

use rusqlite::{params, Connection};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::model::Event;
use crate::projections::catalog::apply_field_lww;

/// Cantidad (con signo) que mueve el evento. Se conserva la lectura tolerante de eventos viejos.
fn stock_delta(kind: &str, p: &Value) -> Result<i64> {
    let qty = || {
        p.get("qty_milli")
            .or_else(|| p.get("delta_milli"))
            .and_then(Value::as_i64)
            .unwrap_or(0)
    };
    Ok(match kind {
        "stock.received" => qty().abs(),
        "stock.loss" => -qty().abs(),
        "stock.counted" => {
            let counted = p.get("counted_milli").and_then(Value::as_i64).unwrap_or(0);
            let prev = p.get("previous_milli").and_then(Value::as_i64).unwrap_or(0);
            counted - prev
        }
        _ => p
            .get("delta_milli")
            .and_then(Value::as_i64)
            .ok_or_else(|| Error::msg("falta delta_milli en ajuste de stock"))?,
    })
}

/// Motivo cuando el evento no trae uno.
fn default_reason(kind: &str) -> &'static str {
    match kind {
        "stock.loss" => "merma",
        "stock.counted" => "conteo",
        "stock.received" => "recepcion",
        _ => "ajuste",
    }
}

pub fn apply_stock_move(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let product_id = p
        .get("product_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta product_id en movimiento de stock"))?;
    let delta_milli = stock_delta(event.kind.as_str(), p)?;
    let reason = p
        .get("reason")
        .and_then(Value::as_str)
        .unwrap_or(default_reason(event.kind.as_str()));

    let ref_id = p
        .get("ref_id")
        .or_else(|| p.get("reference"))
        .or_else(|| p.get("move_id"))
        .and_then(Value::as_str);

    let note = p.get("note").and_then(Value::as_str).unwrap_or("");

    conn.execute(
        "INSERT OR IGNORE INTO stock_moves
            (id, product_id, delta_milli, reason, ref_id, note, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            event.id,
            product_id,
            delta_milli,
            reason,
            ref_id,
            note,
            event.created_at,
            event.device_id,
        ],
    )?;

    // Si la entrada incluye costo unitario, actualizar el costo del producto con LWW (R13)
    if event.kind == "stock.received" {
        if let Some(cost) = p.get("unit_cost_cents").and_then(Value::as_i64) {
            apply_field_lww(
                conn,
                product_id,
                "cost_cents",
                &event.hlc,
                cost,
                "cost_cents",
            )?;
        }
    }

    Ok(())
}

pub fn apply_price_changed(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let product_id = p
        .get("product_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta product_id en price.changed"))?;
    let price_cents = p.get("price_cents").and_then(Value::as_i64).unwrap_or(0);
    let old_price_cents = p
        .get("old_price_cents")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let strategy = p.get("strategy").and_then(Value::as_str).unwrap_or("ALL");
    let reason = p.get("reason").and_then(Value::as_str).unwrap_or("");

    conn.execute(
        "INSERT OR IGNORE INTO price_changes
            (id, product_id, price_cents, old_price_cents, strategy, reason, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            event.id,
            product_id,
            price_cents,
            old_price_cents,
            strategy,
            reason,
            event.created_at,
            event.device_id,
        ],
    )?;

    // Actualizar precio de catálogo con LWW
    apply_field_lww(
        conn,
        product_id,
        "price_cents",
        &event.hlc,
        price_cents,
        "price_cents",
    )?;

    Ok(())
}

pub fn apply_price_scheduled(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let schedule_id = p
        .get("schedule_id")
        .and_then(Value::as_str)
        .unwrap_or(&event.id);
    let product_id = p
        .get("product_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta product_id en price.scheduled"))?;
    let scheduled_price_cents = p
        .get("scheduled_price_cents")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let effective_at = p
        .get("effective_at")
        .or_else(|| p.get("threshold_stock_milli"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let apply_mode = p
        .get("apply_mode")
        .and_then(Value::as_str)
        .unwrap_or("NEW_ONLY");
    let reason = p.get("reason").and_then(Value::as_str).unwrap_or("");

    conn.execute(
        "INSERT OR IGNORE INTO price_schedules
            (schedule_id, product_id, scheduled_price_cents, effective_at, apply_mode, reason, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            schedule_id,
            product_id,
            scheduled_price_cents,
            effective_at,
            apply_mode,
            reason,
            event.created_at,
        ],
    )?;

    Ok(())
}

pub fn apply_price_schedule_cancelled(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let schedule_id = p.get("schedule_id").and_then(Value::as_str).unwrap_or("");
    let product_id = p.get("product_id").and_then(Value::as_str).unwrap_or("");
    let reason = p.get("reason").and_then(Value::as_str).unwrap_or("");

    conn.execute(
        "INSERT OR IGNORE INTO price_schedule_cancellations
            (id, schedule_id, product_id, reason, created_at, hlc)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            event.id,
            schedule_id,
            product_id,
            reason,
            event.created_at,
            event.hlc
        ],
    )?;
    Ok(())
}
