//! Proyección de sesiones de caja, movimientos de efectivo y gastos.

use rusqlite::{params, Connection};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::model::Event;

pub fn apply_cash_open(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let (id, dev_id, opened_at, opening_cents, note) = if let Some(s) = p.get("session") {
        (
            s.get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| Error::msg("falta session.id"))?,
            s.get("device_id")
                .and_then(Value::as_str)
                .unwrap_or(&event.device_id),
            s.get("opened_at")
                .and_then(Value::as_i64)
                .unwrap_or(event.created_at),
            s.get("opening_cents").and_then(Value::as_i64).unwrap_or(0),
            s.get("note").and_then(Value::as_str).unwrap_or(""),
        )
    } else {
        (
            p.get("session_id")
                .and_then(Value::as_str)
                .ok_or_else(|| Error::msg("falta session_id"))?,
            event.device_id.as_str(),
            p.get("opened_at")
                .and_then(Value::as_i64)
                .unwrap_or(event.created_at),
            p.get("initial_cents").and_then(Value::as_i64).unwrap_or(0),
            p.get("note").and_then(Value::as_str).unwrap_or(""),
        )
    };

    conn.execute(
        "INSERT OR IGNORE INTO cash_sessions (id, device_id, opened_at, opening_cents, note)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, dev_id, opened_at, opening_cents, note],
    )?;
    Ok(())
}

pub fn apply_cash_close(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let session_id = p
        .get("session_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta session_id"))?;
    let closed_by = p
        .get("closed_by")
        .and_then(Value::as_str)
        .unwrap_or(&event.actor_id);
    let closed_at = p
        .get("closed_at")
        .and_then(Value::as_i64)
        .unwrap_or(event.created_at);
    let declared = p
        .get("declared_cents")
        .or_else(|| p.get("counted_cents"))
        .and_then(Value::as_i64);
    let expected = p.get("expected_cents").and_then(Value::as_i64).unwrap_or(0);
    let diff = p
        .get("difference_cents")
        .and_then(Value::as_i64)
        .unwrap_or_else(|| declared.map(|d| d - expected).unwrap_or(0));
    let note = p.get("note").and_then(Value::as_str).unwrap_or("");

    conn.execute(
        "INSERT OR IGNORE INTO cash_closes
            (session_id, closed_by, closed_at, declared_cents, expected_cents, difference_cents, note)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![session_id, closed_by, closed_at, declared, expected, diff, note],
    )?;
    Ok(())
}

pub fn apply_cash_move(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let id = p
        .get("move_id")
        .or_else(|| p.get("id"))
        .and_then(Value::as_str)
        .unwrap_or(&event.id);
    let session_id = p
        .get("session_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta session_id"))?;
    let kind = p.get("kind").and_then(Value::as_str).unwrap_or("in");
    let amount = p.get("amount_cents").and_then(Value::as_i64).unwrap_or(0);
    let reason = p.get("reason").and_then(Value::as_str).unwrap_or("");
    let auth = p.get("authorized_by").and_then(Value::as_str);

    conn.execute(
        "INSERT OR IGNORE INTO cash_moves
            (id, session_id, kind, amount_cents, reason, authorized_by, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            id,
            session_id,
            kind,
            amount,
            reason,
            auth,
            event.created_at,
            event.device_id,
        ],
    )?;
    Ok(())
}

pub fn apply_expense_recorded(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let id = p
        .get("expense_id")
        .or_else(|| p.get("id"))
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta expense_id"))?;
    let session_id = p.get("session_id").and_then(Value::as_str);
    let category = p.get("category").and_then(Value::as_str).unwrap_or("");
    let amount = p.get("amount_cents").and_then(Value::as_i64).unwrap_or(0);
    let desc = p
        .get("description")
        .or_else(|| p.get("note"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let recipient = p.get("recipient").and_then(Value::as_str);

    conn.execute(
        "INSERT OR IGNORE INTO expenses
            (id, session_id, category, amount_cents, description, recipient,
             voided, void_reason, voided_by, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, '', NULL, ?7, ?8)",
        params![
            id,
            session_id,
            category,
            amount,
            desc,
            recipient,
            event.created_at,
            event.device_id,
        ],
    )?;
    Ok(())
}

pub fn apply_expense_voided(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let id = p
        .get("expense_id")
        .or_else(|| p.get("id"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let reason = p.get("reason").and_then(Value::as_str).unwrap_or("");

    conn.execute(
        "INSERT OR IGNORE INTO expense_voids (expense_id, reason, voided_by, created_at, hlc)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, reason, event.actor_id, event.created_at, event.hlc],
    )?;
    Ok(())
}
