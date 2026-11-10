//! Proyección de usuarios, auditoría de sesiones y configuración.

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::model::Event;

pub fn apply_user_field_lww<T: rusqlite::ToSql>(
    conn: &Connection,
    user_id: &str,
    field_name: &str,
    hlc: &str,
    value: T,
    column_name: &str,
) -> Result<bool> {
    let affected = conn.execute(
        "INSERT INTO user_fields_hlc (user_id, field_name, hlc)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(user_id, field_name) DO UPDATE SET
             hlc = excluded.hlc
         WHERE excluded.hlc > user_fields_hlc.hlc",
        params![user_id, field_name, hlc],
    )?;
    if affected > 0 {
        let sql = format!("UPDATE users SET {column_name} = ?1 WHERE id = ?2");
        conn.execute(&sql, params![value, user_id])?;
        Ok(true)
    } else {
        Ok(false)
    }
}

fn ensure_user_row_exists(conn: &Connection, user_id: &str, created_at: i64) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO users (id, name, username, role, pin_hash, active, created_at)
         VALUES (?1, '', ?1, 'cajero', '', 1, ?2)",
        params![user_id, created_at],
    )?;
    Ok(())
}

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

    ensure_user_row_exists(conn, id, event.created_at)?;
    apply_user_field_lww(conn, id, "name", &event.hlc, name, "name")?;
    apply_user_field_lww(conn, id, "username", &event.hlc, username, "username")?;
    apply_user_field_lww(conn, id, "role", &event.hlc, role, "role")?;
    apply_user_field_lww(conn, id, "pin_hash", &event.hlc, pin_hash, "pin_hash")?;
    apply_user_field_lww(conn, id, "active", &event.hlc, active, "active")?;
    Ok(())
}

pub fn apply_user_updated(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let id = p
        .get("user_id")
        .or_else(|| p.get("id"))
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta user_id"))?;

    ensure_user_row_exists(conn, id, event.created_at)?;

    if let Some(name) = p.get("name").and_then(Value::as_str) {
        apply_user_field_lww(conn, id, "name", &event.hlc, name, "name")?;
    }
    if let Some(username) = p.get("username").and_then(Value::as_str) {
        apply_user_field_lww(conn, id, "username", &event.hlc, username, "username")?;
    }
    if let Some(role) = p.get("role").and_then(Value::as_str) {
        apply_user_field_lww(conn, id, "role", &event.hlc, role, "role")?;
    }
    if let Some(pin_hash) = p.get("pin_hash").and_then(Value::as_str) {
        apply_user_field_lww(conn, id, "pin_hash", &event.hlc, pin_hash, "pin_hash")?;
    }
    if let Some(active) = p.get("active").and_then(Value::as_bool) {
        apply_user_field_lww(conn, id, "active", &event.hlc, active as i64, "active")?;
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

    ensure_user_row_exists(conn, id, event.created_at)?;
    apply_user_field_lww(conn, id, "pin_hash", &event.hlc, pin_hash, "pin_hash")?;
    Ok(())
}

pub fn apply_user_disabled(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let id = p
        .get("user_id")
        .or_else(|| p.get("id"))
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta user_id"))?;

    ensure_user_row_exists(conn, id, event.created_at)?;
    apply_user_field_lww(conn, id, "active", &event.hlc, 0i64, "active")?;
    Ok(())
}

pub fn apply_user_deactivated(conn: &Connection, event: &Event) -> Result<()> {
    apply_user_disabled(conn, event)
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

    let ended_at: Option<i64> = conn
        .query_row(
            "SELECT ended_at FROM session_ends WHERE session_id = ?1",
            params![session_id],
            |r| r.get(0),
        )
        .optional()?;

    conn.execute(
        "INSERT OR IGNORE INTO sessions_log (session_id, user_id, device_id, started_at, ended_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![session_id, user_id, event.device_id, started_at, ended_at],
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
        "INSERT OR IGNORE INTO session_ends (session_id, ended_at, hlc, created_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![session_id, ended_at, event.hlc, event.created_at],
    )?;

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

/// Al aceptar una venta en revisión, proyecta su evento guardado (si aún no está en el log).
fn apply_quarantined_event(conn: &Connection, quarantine_id: &str) -> Result<()> {
    let already_in_events: bool = conn
        .query_row(
            "SELECT 1 FROM events WHERE id = ?1",
            params![quarantine_id],
            |_| Ok(true),
        )
        .optional()?
        .unwrap_or(false);
    if already_in_events {
        return Ok(());
    }
    let event_json: Option<String> = conn
        .query_row(
            "SELECT event_json FROM quarantine WHERE quarantine_id = ?1",
            params![quarantine_id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(json_str) = event_json.filter(|j| !j.is_empty()) {
        if let Ok(target_event) = serde_json::from_str::<Event>(&json_str) {
            crate::projections::apply(conn, &target_event)?;
        }
    }
    Ok(())
}

pub fn apply_quarantine_resolved(conn: &Connection, event: &Event) -> Result<()> {
    let p: crate::events::payloads::DeviceQuarantineResolvedPayload =
        serde_json::from_value(event.payload.clone()).map_err(|e| {
            Error::msg(format!(
                "Esquema inválido para device.quarantine_resolved: {e}"
            ))
        })?;

    let note = p.resolution_note.as_deref().unwrap_or("");
    let actor_id = if event.actor_id.is_empty() {
        &event.device_id
    } else {
        &event.actor_id
    };

    conn.execute(
        "INSERT OR IGNORE INTO quarantine_resolutions
            (quarantine_id, device_id, action, resolution_note, resolved_by, hlc, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            p.quarantine_id,
            event.device_id,
            p.action,
            note,
            actor_id,
            event.hlc,
            event.created_at,
        ],
    )?;

    let new_status = if p.action == "apply" {
        "accepted"
    } else {
        "rejected"
    };
    conn.execute(
        "UPDATE quarantine SET status = ?1, resolution_note = ?2 WHERE quarantine_id = ?3",
        params![new_status, note, p.quarantine_id],
    )?;

    if p.action == "apply" {
        apply_quarantined_event(conn, &p.quarantine_id)?;
    }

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
        "INSERT INTO settings (key, value, updated_at, hlc)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(key) DO UPDATE SET
            value = excluded.value,
            updated_at = excluded.updated_at,
            hlc = excluded.hlc
         WHERE excluded.hlc > settings.hlc",
        params![key, value, event.created_at, event.hlc],
    )?;
    Ok(())
}
