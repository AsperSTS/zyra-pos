//! Consultas de dispositivos, revocaciones y cuarentena (R62).

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuarantineRow {
    pub quarantine_id: String,
    pub device_id: String,
    pub reason: String,
    pub quarantined_at: i64,
    pub status: String,
    pub resolution_note: String,
    pub event_json: String,
}

/// Lista los eventos en cuarentena, opcionalmente filtrados por `status`.
pub fn list_quarantine(conn: &Connection, status: Option<&str>) -> Result<Vec<QuarantineRow>> {
    let mut sql = "SELECT quarantine_id, device_id, reason, quarantined_at, status, resolution_note, event_json
                   FROM quarantine".to_string();
    if let Some(s) = status {
        sql.push_str(" WHERE status = ?1 ORDER BY quarantined_at DESC");
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([s], |r| {
            Ok(QuarantineRow {
                quarantine_id: r.get(0)?,
                device_id: r.get(1)?,
                reason: r.get(2)?,
                quarantined_at: r.get(3)?,
                status: r.get(4)?,
                resolution_note: r.get(5)?,
                event_json: r.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    } else {
        sql.push_str(" ORDER BY quarantined_at DESC");
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], |r| {
            Ok(QuarantineRow {
                quarantine_id: r.get(0)?,
                device_id: r.get(1)?,
                reason: r.get(2)?,
                quarantined_at: r.get(3)?,
                status: r.get(4)?,
                resolution_note: r.get(5)?,
                event_json: r.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }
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
