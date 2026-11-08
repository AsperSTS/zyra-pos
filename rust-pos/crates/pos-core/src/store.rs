//! El log y su estado.
//!
//! `emit` y `emit_batch` agregan hechos locales atómicos; `import` recibe hechos de otro dispositivo.
//! Ambos pasan por la misma proyección, así que el estado final no depende de
//! quién llegó primero.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::clock::{Clock, SystemClock};
use crate::db;
use crate::error::{Error, Result};
use crate::events::{EventKind, NewEvent};
use crate::hlc::Hlc;
use crate::model::{Event, Head};
use crate::projections::{self, PROJECTION_TABLES};

pub use import::ImportReport;

pub struct Store {
    pub conn: Connection,
    pub device_id: String,
    pub device_name: String,
    pub short_code: String,
    pub store_id: String,
    pub sync_token: String,
    pub clock: Arc<dyn Clock>,
    hlc: Hlc,
    seq: i64,
    on_change: Option<Box<dyn Fn() + Send>>,
}

impl Store {
    pub fn open(path: impl AsRef<Path>, name: &str) -> Result<Self> {
        Self::open_with_clock(path, name, Arc::new(SystemClock))
    }

    pub fn open_with_clock(
        path: impl AsRef<Path>,
        name: &str,
        clock: Arc<dyn Clock>,
    ) -> Result<Self> {
        let path_ref = path.as_ref();
        if path_ref.exists() && fs::metadata(path_ref).map(|m| m.len() > 0).unwrap_or(false) {
            let probe =
                Connection::open_with_flags(path_ref, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            let check: String = probe.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
            if check != "ok" {
                return Err(Error::msg(format!("Base de datos dañada: {check}")));
            }
        }
        let conn = Connection::open(path_ref)?;
        db::configure(&conn)?;
        db::migrate(&conn)?;
        Self::finish_conn(conn, name, clock)
    }

    pub fn open_memory(name: &str) -> Result<Self> {
        Self::open_memory_with_clock(name, Arc::new(SystemClock))
    }

    pub fn open_memory_with_clock(name: &str, clock: Arc<dyn Clock>) -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        db::configure(&conn)?;
        db::migrate(&conn)?;
        Self::finish_conn(conn, name, clock)
    }

    pub fn finish_conn(conn: Connection, name: &str, clock: Arc<dyn Clock>) -> Result<Self> {
        let device_id = match meta_get(&conn, "device_id")? {
            Some(id) => id,
            None => {
                let id = Uuid::now_v7().to_string();
                let clean: String = id.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
                let short = clean[clean.len() - 4..].to_uppercase();
                let token = Uuid::now_v7().simple().to_string()[..16].to_string();
                meta_set(&conn, "device_id", &id)?;
                meta_set(&conn, "short_code", &short)?;
                meta_set(&conn, "device_name", name)?;
                meta_set(&conn, "sync_token", &token)?;
                id
            }
        };

        let store_id = match meta_get(&conn, "store_id")? {
            Some(id) => id,
            None => {
                let id = Uuid::now_v7().to_string();
                meta_set(&conn, "store_id", &id)?;
                id
            }
        };

        let short_code = meta_get(&conn, "short_code")?
            .unwrap_or_else(|| device_id.chars().rev().take(4).collect());
        let device_name = meta_get(&conn, "device_name")?.unwrap_or_else(|| name.to_string());
        let sync_token = meta_get(&conn, "sync_token")?.unwrap_or_default();
        let last_hlc = meta_get(&conn, "last_hlc")?;
        let hlc = last_hlc
            .as_deref()
            .and_then(Hlc::parse)
            .unwrap_or_else(|| Hlc::zero(&device_id));
        let seq = meta_get(&conn, "last_seq")?
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);

        Ok(Self {
            conn,
            device_id,
            device_name,
            short_code,
            store_id,
            sync_token,
            clock,
            hlc,
            seq,
            on_change: None,
        })
    }

    /// Asigna una implementación de reloj personalizada (útil para pruebas).
    pub fn set_clock(&mut self, clock: Arc<dyn Clock>) {
        self.clock = clock;
    }

    /// Avisa cada vez que se agrega un hecho local. Los hechos importados no avisan.
    pub fn set_on_change(&mut self, notify: impl Fn() + Send + 'static) {
        self.on_change = Some(Box::new(notify));
    }

    pub fn peek_next_seq(&self) -> i64 {
        self.seq + 1
    }

    pub fn set_device_name(&mut self, name: &str) -> Result<()> {
        meta_set(&self.conn, "device_name", name)?;
        self.device_name = name.to_string();
        Ok(())
    }

    /// Incrementa y devuelve el siguiente número de venta consecutivo y folio (R26).
    pub fn next_sale_number(&self, conn: &Connection) -> Result<(i64, String)> {
        Self::compute_next_sale_number(&self.short_code, conn)
    }

    fn compute_next_sale_number(short_code: &str, conn: &Connection) -> Result<(i64, String)> {
        let current: i64 = meta_get(conn, "sale_seq")?
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let next = current + 1;
        meta_set(conn, "sale_seq", &next.to_string())?;
        let folio = format!("{}-{:05}", short_code, next);
        Ok((next, folio))
    }

    /// Agrega un hecho local y lo proyecta en la misma transacción llamando a `emit_batch`.
    pub fn emit(&mut self, kind: &str, payload: Value) -> Result<Event> {
        let mut emitted = self.emit_batch(None, vec![NewEvent::new(kind, payload)])?;
        emitted
            .pop()
            .ok_or_else(|| Error::msg("no se emitió el evento"))
    }

    /// Emite múltiples eventos en una sola transacción atómica (B3, B13).
    /// Si cualquiera falla, ningún evento se persiste.
    pub fn emit_batch(&mut self, actor: Option<&str>, events: Vec<NewEvent>) -> Result<Vec<Event>> {
        if events.is_empty() {
            return Ok(Vec::new());
        }

        let now = self.clock.now_ms();
        let mut current_seq = self.seq;
        let mut last_hash = self.last_hash()?;
        let mut emitted = Vec::with_capacity(events.len());
        let short_code = self.short_code.clone();
        let store_id = self.store_id.clone();
        let device_id = self.device_id.clone();
        let actor_id = actor.unwrap_or("").to_string();
        let builder = EventBuilder {
            device_id: &device_id,
            store_id: &store_id,
            actor_id: &actor_id,
            created_at: now,
        };

        let tx = self.conn.transaction()?;

        for mut new_ev in events {
            current_seq += 1;
            let hlc = self.hlc.tick(now);
            let prev_hash = last_hash;

            // Si es venta, asegurar asignación correlativa de folio y número si no están presentes (R26)
            if new_ev.kind == EventKind::SaleCompleted.as_str() {
                let (next_n, folio) = Self::compute_next_sale_number(&short_code, &tx)?;
                apply_sale_numbering(&mut new_ev.payload, next_n, &folio);
            }

            #[cfg(debug_assertions)]
            crate::events::payloads::validate_event_schema(&new_ev.kind, &new_ev.payload)?;

            let (event, payload_json) = builder.seal(new_ev, current_seq, hlc, prev_hash)?;
            insert_event(&tx, &event, &payload_json)?;

            projections::apply(&tx, &event)?;

            last_hash = event.hash.clone();
            emitted.push(event);
        }

        if let Some(last_event) = emitted.last() {
            save_cursor(&tx, last_event)?;
        }
        tx.commit()?;

        self.seq = current_seq;
        if let Some(notify) = &self.on_change {
            notify();
        }

        Ok(emitted)
    }

    pub fn export_since(&self, device: Option<&str>, after: i64, limit: i64) -> Result<Vec<Event>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, device_id, seq, hlc, kind, schema_ver, payload,
                    prev_hash, hash, created_at, store_id, actor_id
             FROM events
             WHERE (?1 IS NULL OR device_id = ?1) AND seq > ?2
             ORDER BY device_id, seq
             LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![device, after, limit], row_to_event)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn all_events(&self) -> Result<Vec<Event>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, device_id, seq, hlc, kind, schema_ver, payload,
                    prev_hash, hash, created_at, store_id, actor_id
             FROM events ORDER BY hlc, id",
        )?;
        let rows = stmt.query_map([], row_to_event)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn heads(&self) -> Result<Vec<Head>> {
        let mut stmt = self.conn.prepare(
            "SELECT e.device_id, e.seq, e.hash
             FROM events e
             JOIN (SELECT device_id, MAX(seq) AS seq FROM events GROUP BY device_id) m
               ON e.device_id = m.device_id AND e.seq = m.seq",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Head {
                device_id: row.get(0)?,
                seq: row.get(1)?,
                hash: row.get(2)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn max_seq_for(&self, device_id: &str) -> Result<i64> {
        let value = self.conn.query_row(
            "SELECT COALESCE(MAX(seq), 0) FROM events WHERE device_id = ?1",
            params![device_id],
            |row| row.get(0),
        )?;
        Ok(value)
    }

    pub fn event_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))?)
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        meta_get(&self.conn, key)
    }

    fn last_hash(&self) -> Result<String> {
        let value = self
            .conn
            .query_row(
                "SELECT hash FROM events WHERE device_id = ?1 ORDER BY seq DESC LIMIT 1",
                params![self.device_id],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        Ok(value.unwrap_or_default())
    }
}

/// Datos fijos de un lote: quién emite, desde qué equipo y a qué hora.
struct EventBuilder<'a> {
    device_id: &'a str,
    store_id: &'a str,
    actor_id: &'a str,
    created_at: i64,
}

impl EventBuilder<'_> {
    /// Encadena el evento con el hash anterior y lo deja listo para guardar. Devuelve también su JSON.
    fn seal(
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
fn save_cursor(tx: &rusqlite::Transaction<'_>, last: &Event) -> Result<()> {
    meta_set(tx, "last_seq", &last.seq.to_string())?;
    meta_set(tx, "last_hlc", &last.hlc)
}

/// Rellena `sale_number` y `folio` si faltan o vienen vacíos.
fn fill_sale_numbering(map: &mut serde_json::Map<String, Value>, number: i64, folio: &str) {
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
fn apply_sale_numbering(payload: &mut Value, number: i64, folio: &str) {
    let Value::Object(map) = payload else {
        return;
    };
    if let Some(Value::Object(sale)) = map.get_mut("sale") {
        fill_sale_numbering(sale, number, folio);
    }
    fill_sale_numbering(map, number, folio);
}

/// Guarda un evento en la tabla `events` como ya aplicado.
fn insert_event(tx: &rusqlite::Transaction<'_>, event: &Event, payload_json: &str) -> Result<()> {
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

fn row_to_event(row: &rusqlite::Row<'_>) -> rusqlite::Result<Event> {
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

impl From<Error> for String {
    fn from(value: Error) -> Self {
        value.to_string()
    }
}

mod import;
mod state;

#[cfg(test)]
mod tests;
