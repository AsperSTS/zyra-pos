//! Consultas de dispositivos, revocaciones y cuarentena (R62).

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuarantineRow {
    pub quarantine_id: String,
    pub device_id: String,
    /// Nombre legible del equipo de origen (nunca el identificador interno).
    pub device_name: String,
    pub reason: String,
    pub quarantined_at: i64,
    pub status: String,
    pub resolution_note: String,
    pub event_json: String,
}

/// Nombre legible de un equipo: el propio, uno emparejado o, si ya no se conoce, "Equipo desconocido".
pub fn device_label(conn: &Connection, device_id: &str) -> Result<String> {
    let own: Option<String> = conn
        .query_row(
            "SELECT m.value FROM meta m
             WHERE m.key = 'device_name'
               AND EXISTS (SELECT 1 FROM meta d WHERE d.key = 'device_id' AND d.value = ?1)",
            params![device_id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(name) = own.filter(|n| !n.trim().is_empty()) {
        return Ok(name);
    }
    let peer: Option<String> = conn
        .query_row(
            "SELECT name FROM peers WHERE device_id = ?1",
            params![device_id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(peer
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "Equipo desconocido".to_string()))
}

/// Lista los eventos en cuarentena, opcionalmente filtrados por `status`.
pub fn list_quarantine(conn: &Connection, status: Option<&str>) -> Result<Vec<QuarantineRow>> {
    let mut stmt = conn.prepare(
        "SELECT quarantine_id, device_id, reason, quarantined_at, status, resolution_note, event_json
         FROM quarantine
         WHERE (?1 IS NULL OR status = ?1)
         ORDER BY quarantined_at DESC",
    )?;
    let raw = stmt
        .query_map(params![status], |r| {
            Ok(QuarantineRow {
                quarantine_id: r.get(0)?,
                device_id: r.get(1)?,
                device_name: String::new(),
                reason: r.get(2)?,
                quarantined_at: r.get(3)?,
                status: r.get(4)?,
                resolution_note: r.get(5)?,
                event_json: r.get(6)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    raw.into_iter()
        .map(|mut row| {
            row.device_name = device_label(conn, &row.device_id)?;
            Ok(row)
        })
        .collect()
}

/// Verifica si un dispositivo está revocado.
pub fn is_device_revoked(conn: &Connection, device_id: &str) -> Result<bool> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM device_revocations WHERE device_id = ?1",
        [device_id],
        |r| r.get(0),
    )?;
    Ok(count > 0)
}
