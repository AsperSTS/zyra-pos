//! Sellado y guardado de eventos: cadena de hashes, numeración de ventas y lectura de filas.

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::*;

/// Datos fijos de un lote: quién emite, desde qué equipo y a qué hora.
pub(super) struct EventBuilder<'a> {
    pub(super) device_id: &'a str,
    pub(super) store_id: &'a str,
    pub(super) actor_id: &'a str,
    pub(super) created_at: i64,
}

impl EventBuilder<'_> {
    /// Encadena el evento con el hash anterior y lo deja listo para guardar. Devuelve también su JSON.
    pub(super) fn seal(
        &self,
        new_ev: NewEvent,
        seq: i64,
        hlc: String,
        prev_hash: String,
    ) -> Result<(Event, String)> {
        let payload_json = serde_json::to_string(&new_ev.payload)?;
        let hash = hash_event(&prev_hash, self.device_id, seq, &new_ev.kind, &payload_json);
        let event = Event {
            id: Uuid::now_v7().to_string(),
            device_id: self.device_id.to_string(),
            store_id: self.store_id.to_string(),
            seq,
            hlc,
            kind: new_ev.kind,
            schema_ver: 2,
            actor_id: self.actor_id.to_string(),
            payload: new_ev.payload,
            prev_hash,
            hash,
            created_at: self.created_at,
        };
        Ok((event, payload_json))
    }
}

/// Recuerda hasta dónde llegó este equipo (secuencia y reloj lógico).
pub(super) fn save_cursor(tx: &rusqlite::Transaction<'_>, last: &Event) -> Result<()> {
    meta_set(tx, "last_seq", &last.seq.to_string())?;
    meta_set(tx, "last_hlc", &last.hlc)
}

/// Rellena `sale_number` y `folio` si faltan o vienen vacíos.
pub(super) fn fill_sale_numbering(
    map: &mut serde_json::Map<String, Value>,
    number: i64,
    folio: &str,
) {
    if map.get("sale_number").and_then(Value::as_i64).unwrap_or(0) == 0 {
        map.insert("sale_number".to_string(), Value::from(number));
    }
    if map
        .get("folio")
        .and_then(Value::as_str)
        .unwrap_or("")
        .is_empty()
    {
        map.insert("folio".to_string(), Value::from(folio));
    }
}

/// Numeración correlativa de una venta (R26): en `sale` y en la raíz del payload.
pub(super) fn apply_sale_numbering(payload: &mut Value, number: i64, folio: &str) {
    let Value::Object(map) = payload else {
        return;
    };
    if let Some(Value::Object(sale)) = map.get_mut("sale") {
        fill_sale_numbering(sale, number, folio);
    }
    fill_sale_numbering(map, number, folio);
}

/// Guarda un evento en la tabla `events` como ya aplicado.
pub(super) fn insert_event(
    tx: &rusqlite::Transaction<'_>,
    event: &Event,
    payload_json: &str,
) -> Result<()> {
    tx.execute(
        "INSERT INTO events
            (id, device_id, store_id, seq, hlc, kind, schema_ver, actor_id, payload, prev_hash, hash, created_at, applied)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 1)",
        params![
            event.id,
            event.device_id,
            event.store_id,
            event.seq,
            event.hlc,
            event.kind,
            event.schema_ver,
            event.actor_id,
            payload_json,
            event.prev_hash,
            event.hash,
            event.created_at,
        ],
    )?;
    Ok(())
}

pub fn hash_event(prev: &str, device: &str, seq: i64, kind: &str, payload: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(prev.as_bytes());
    hasher.update(b"|");
    hasher.update(device.as_bytes());
    hasher.update(b"|");
    hasher.update(seq.to_string().as_bytes());
    hasher.update(b"|");
    hasher.update(kind.as_bytes());
    hasher.update(b"|");
    hasher.update(payload.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn meta_get(conn: &Connection, key: &str) -> Result<Option<String>> {
    let value = conn
        .query_row(
            "SELECT value FROM meta WHERE key = ?1",
            params![key],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    Ok(value)
}

pub fn meta_set(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub(super) fn row_to_event(row: &rusqlite::Row<'_>) -> rusqlite::Result<Event> {
    let payload_json: String = row.get(6)?;
    let payload = serde_json::from_str(&payload_json).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(6, rusqlite::types::Type::Text, Box::new(e))
    })?;
    Ok(Event {
        id: row.get(0)?,
        device_id: row.get(1)?,
        seq: row.get(2)?,
        hlc: row.get(3)?,
        kind: row.get(4)?,
        schema_ver: row.get(5)?,
        payload,
        prev_hash: row.get(7)?,
        hash: row.get(8)?,
        created_at: row.get(9)?,
        store_id: row.get::<_, Option<String>>(10)?.unwrap_or_default(),
        actor_id: row.get::<_, Option<String>>(11)?.unwrap_or_default(),
    })
}
