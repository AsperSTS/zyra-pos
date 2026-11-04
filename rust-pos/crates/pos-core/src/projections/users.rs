//! Proyección de usuarios, auditoría de sesiones y configuración.

use rusqlite::{params, Connection};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::model::Event;

pub fn apply_user_created(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let id = p
        .get("user_id")
        .or_else(|| p.get("id"))
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta user_id"))?;
    let name = p.get("name").and_then(Value::as_str).unwrap_or("");
    let username = p.get("username").and_then(Value::as_str).unwrap_or(name);
    let role = p.get("role").and_then(Value::as_str).unwrap_or("cajero");
    let pin_hash = p.get("pin_hash").and_then(Value::as_str).unwrap_or("");
    let active = p.get("active").and_then(Value::as_bool).unwrap_or(true) as i64;

    conn.execute(
        "INSERT INTO users (id, name, username, role, pin_hash, active, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(id) DO UPDATE SET
            name = CASE WHEN excluded.name != '' THEN excluded.name ELSE users.name END,
            username = CASE WHEN excluded.username != '' THEN excluded.username ELSE users.username END,
            role = CASE WHEN excluded.role != '' THEN excluded.role ELSE users.role END,
            pin_hash = CASE WHEN excluded.pin_hash != '' THEN excluded.pin_hash ELSE users.pin_hash END,
            active = excluded.active",
        params![id, name, username, role, pin_hash, active, event.created_at],
    )?;
    Ok(())
}

pub fn apply_user_updated(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let id = p
        .get("user_id")
        .or_else(|| p.get("id"))
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta user_id"))?;

    if let Some(name) = p.get("name").and_then(Value::as_str) {
        conn.execute(
            "UPDATE users SET name = ?1 WHERE id = ?2",
            params![name, id],
        )?;
    }
    if let Some(username) = p.get("username").and_then(Value::as_str) {
        conn.execute(
            "UPDATE users SET username = ?1 WHERE id = ?2",
            params![username, id],
        )?;
    }
    if let Some(role) = p.get("role").and_then(Value::as_str) {
        conn.execute(
            "UPDATE users SET role = ?1 WHERE id = ?2",
            params![role, id],
        )?;
    }
    if let Some(pin_hash) = p.get("pin_hash").and_then(Value::as_str) {
        conn.execute(
            "UPDATE users SET pin_hash = ?1 WHERE id = ?2",
            params![pin_hash, id],
        )?;
    }
    if let Some(active) = p.get("active").and_then(Value::as_bool) {
        conn.execute(
            "UPDATE users SET active = ?1 WHERE id = ?2",
            params![active as i64, id],
        )?;
    }
    Ok(())
}

pub fn apply_user_pin_changed(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let id = p
        .get("user_id")
        .or_else(|| p.get("id"))
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta user_id"))?;
    let pin_hash = p
        .get("pin_hash")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta pin_hash"))?;

    conn.execute(
        "INSERT INTO users (id, name, username, role, pin_hash, active, created_at)
         VALUES (?1, '', '', 'cajero', ?2, 1, ?3)
         ON CONFLICT(id) DO UPDATE SET pin_hash = excluded.pin_hash",
        params![id, pin_hash, event.created_at],
    )?;
    Ok(())
}

pub fn apply_user_deactivated(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let id = p
        .get("user_id")
        .or_else(|| p.get("id"))
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta user_id"))?;

    conn.execute("UPDATE users SET active = 0 WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn apply_session_started(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let session_id = p
        .get("session_id")
        .and_then(Value::as_str)
        .unwrap_or(&event.id);
    let user_id = p.get("user_id").and_then(Value::as_str).unwrap_or("");
    let started_at = p
        .get("started_at")
        .and_then(Value::as_i64)
        .unwrap_or(event.created_at);

    conn.execute(
        "INSERT OR IGNORE INTO sessions_log (session_id, user_id, device_id, started_at, ended_at)
         VALUES (?1, ?2, ?3, ?4, NULL)",
        params![session_id, user_id, event.device_id, started_at],
    )?;
    Ok(())
}

pub fn apply_session_ended(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let session_id = p
        .get("session_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta session_id"))?;
    let ended_at = p
        .get("ended_at")
        .and_then(Value::as_i64)
        .unwrap_or(event.created_at);

    conn.execute(
        "UPDATE sessions_log SET ended_at = ?1 WHERE session_id = ?2",
        params![ended_at, session_id],
    )?;
    Ok(())
}

pub fn apply_device_revocation(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let dev_id = p
        .get("device_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta device_id"))?;
    let reason = p.get("reason").and_then(Value::as_str).unwrap_or("");
    let revoked_by = p
        .get("revoked_by")
        .and_then(Value::as_str)
        .unwrap_or(&event.actor_id);
    let revoked_at = p
        .get("revoked_at")
        .and_then(Value::as_i64)
        .unwrap_or(event.created_at);

    conn.execute(
        "INSERT OR IGNORE INTO device_revocations (device_id, revoked_by, reason, revoked_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![dev_id, revoked_by, reason, revoked_at],
    )?;
    Ok(())
}

pub fn apply_setting_updated(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let key = p
        .get("key")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta key"))?;
    let value = p.get("value").and_then(Value::as_str).unwrap_or("");

    conn.execute(
        "INSERT INTO settings (key, value, updated_at)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET
            value = excluded.value,
            updated_at = excluded.updated_at
         WHERE excluded.updated_at >= settings.updated_at",
        params![key, value, event.created_at],
    )?;
    Ok(())
}
