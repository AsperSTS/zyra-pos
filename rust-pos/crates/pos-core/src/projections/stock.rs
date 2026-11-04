//! Proyección de movimientos de inventario (`stock_moves`).

use rusqlite::{params, Connection};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::model::Event;

pub fn apply_stock_move(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let product_id = p
        .get("product_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta product_id en movimiento de stock"))?;

    let delta_milli = if let Some(delta) = p.get("delta_milli").and_then(Value::as_i64) {
        delta
    } else if let Some(loss) = p.get("qty_milli").and_then(Value::as_i64) {
        -loss.abs()
    } else if let Some(counted) = p.get("counted_milli").and_then(Value::as_i64) {
        let prev = p.get("previous_milli").and_then(Value::as_i64).unwrap_or(0);
        counted - prev
    } else {
        return Err(Error::msg("falta delta_milli, qty_milli o counted_milli"));
    };

    let reason = p
        .get("reason")
        .and_then(Value::as_str)
        .unwrap_or(match event.kind.as_str() {
            "stock.loss" => "merma",
            "stock.counted" => "conteo",
            "stock.received" => "recepcion",
            _ => "ajuste",
        });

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

    Ok(())
}
