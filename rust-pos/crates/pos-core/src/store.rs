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
use crate::events::NewEvent;
use crate::hlc::Hlc;
use crate::model::{Event, Head};
use crate::projections::{self, PROJECTION_TABLES};

/// Reporte detallado del resultado de importación de eventos remotos (B10, B11).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImportReport {
    pub applied: usize,
    pub duplicates: usize,
    pub conflicts: usize,
    pub quarantined: usize,
}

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

        let tx = self.conn.transaction()?;

        for mut new_ev in events {
            current_seq += 1;
            let hlc = self.hlc.tick(now);
            let prev_hash = last_hash;

            // Si es venta, asegurar asignación correlativa de folio y número si no están presentes (R26)
            if new_ev.kind == "sale.completed" {
                let (next_n, folio) = Self::compute_next_sale_number(&short_code, &tx)?;
                if let Value::Object(ref mut map) = new_ev.payload {
                    if let Some(Value::Object(ref mut sale_map)) = map.get_mut("sale") {
                        if !sale_map.contains_key("sale_number")
                            || sale_map["sale_number"].as_i64().unwrap_or(0) == 0
                        {
                            sale_map.insert("sale_number".to_string(), Value::from(next_n));
                        }
                        if !sale_map.contains_key("folio")
                            || sale_map["folio"].as_str().unwrap_or("").is_empty()
                        {
                            sale_map.insert("folio".to_string(), Value::from(folio.clone()));
                        }
                    }
                    if !map.contains_key("sale_number")
                        || map["sale_number"].as_i64().unwrap_or(0) == 0
                    {
                        map.insert("sale_number".to_string(), Value::from(next_n));
                    }
                    if !map.contains_key("folio") || map["folio"].as_str().unwrap_or("").is_empty()
                    {
                        map.insert("folio".to_string(), Value::from(folio));
                    }
                }
            }

            let payload_json = serde_json::to_string(&new_ev.payload)?;
            let hash = hash_event(
                &prev_hash,
                &device_id,
                current_seq,
                &new_ev.kind,
                &payload_json,
            );

            let event = Event {
                id: Uuid::now_v7().to_string(),
                device_id: device_id.clone(),
                store_id: store_id.clone(),
                seq: current_seq,
                hlc,
                kind: new_ev.kind,
                schema_ver: 2,
                actor_id: actor.unwrap_or("").to_string(),
                payload: new_ev.payload,
                prev_hash,
                hash: hash.clone(),
                created_at: now,
            };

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

            projections::apply(&tx, &event)?;

            last_hash = hash;
            emitted.push(event);
        }

        if let Some(last_event) = emitted.last() {
            meta_set(&tx, "last_seq", &last_event.seq.to_string())?;
            meta_set(&tx, "last_hlc", &last_event.hlc)?;
        }
        tx.commit()?;

        self.seq = current_seq;
        if let Some(notify) = &self.on_change {
            notify();
        }

        Ok(emitted)
    }

    /// Importa eventos de otro dispositivo. Devuelve la cantidad de eventos aplicados.
    pub fn import(&mut self, events: &[Event]) -> Result<usize> {
        Ok(self.import_report(events)?.applied)
    }

    /// Importa eventos de otro dispositivo y devuelve un reporte detallado (B10, B11).
    pub fn import_report(&mut self, events: &[Event]) -> Result<ImportReport> {
        let (report, _) = self.import_internal(events)?;
        Ok(report)
    }

    /// Como `import`, pero devuelve solo los eventos que se aplicaron ahora
    /// (los repetidos se descartan). Sirve para avisar qué cambió.
    pub fn import_applied(&mut self, events: &[Event]) -> Result<Vec<Event>> {
        let (_, applied) = self.import_internal(events)?;
        Ok(applied)
    }

    fn import_internal(&mut self, events: &[Event]) -> Result<(ImportReport, Vec<Event>)> {
        // 1. Verificación de integridad criptográfica de todo el lote (B10)
        for event in events {
            let payload_json = serde_json::to_string(&event.payload)?;
            let expected_hash = hash_event(
                &event.prev_hash,
                &event.device_id,
                event.seq,
                &event.kind,
                &payload_json,
            );
            if event.hash != expected_hash {
                return Err(Error::msg(format!(
                    "error de integridad: hash del evento {} no coincide",
                    event.id
                )));
            }
        }

        let mut sorted = events.to_vec();
        sorted.sort_by(|a, b| a.hlc.cmp(&b.hlc).then_with(|| a.id.cmp(&b.id)));

        let mut applied = Vec::new();
        let mut duplicates = 0;
        let mut conflicts = 0;
        let mut quarantined = 0;
        let now = self.clock.now_ms();
        let tx = self.conn.transaction()?;

        for event in &sorted {
            self.hlc.observe(&event.hlc, now);

            // R62: Si el equipo está revocado y no es el evento de revocación ni ha sido aceptado previamente, a cuarentena
            let is_accepted: bool = tx
                .query_row(
                    "SELECT 1 FROM quarantine WHERE quarantine_id = ?1 AND status = 'accepted'",
                    params![event.id],
                    |_| Ok(true),
                )
                .unwrap_or(false);

            let is_revoked: bool = tx
                .query_row(
                    "SELECT 1 FROM device_revocations WHERE device_id = ?1",
                    params![event.device_id],
                    |_| Ok(true),
                )
                .unwrap_or(false);

            if !is_accepted && is_revoked && event.kind != "device.revoked" {
                let event_json = serde_json::to_string(event)?;
                tx.execute(
                    "INSERT OR IGNORE INTO quarantine
                        (quarantine_id, device_id, reason, quarantined_at, status, resolution_note)
                     VALUES (?1, ?2, 'device_revoked', ?3, 'quarantined', ?4)",
                    params![event.id, event.device_id, now, event_json],
                )?;
                quarantined += 1;
                continue;
            }

            // 2. Detección de bifurcaciones y conflictos de secuencia (B11)
            let existing: Option<String> = tx
                .query_row(
                    "SELECT id FROM events WHERE device_id = ?1 AND seq = ?2",
                    params![event.device_id, event.seq],
                    |row| row.get(0),
                )
                .optional()?;

            if let Some(existing_id) = existing {
                if existing_id == event.id {
                    duplicates += 1;
                } else {
                    conflicts += 1;
                    let conflict_id = Uuid::now_v7().to_string();
                    tx.execute(
                        "INSERT INTO event_conflicts
                            (id, device_id, seq, existing_id, incoming_id, detected_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                        params![
                            conflict_id,
                            event.device_id,
                            event.seq,
                            existing_id,
                            event.id,
                            now,
                        ],
                    )?;
                }
                continue;
            }

            let payload_json = serde_json::to_string(&event.payload)?;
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

            projections::apply(&tx, event)?;
            applied.push(event.clone());
        }

        meta_set(&tx, "last_hlc", &self.hlc.encode())?;
        tx.commit()?;

        let report = ImportReport {
            applied: applied.len(),
            duplicates,
            conflicts,
            quarantined,
        };
        Ok((report, applied))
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

    /// Huella del estado proyectado. Dos dispositivos convergen si coincide.
    pub fn state_hash(&self) -> Result<String> {
        let mut state = serde_json::Map::new();
        for &table in PROJECTION_TABLES {
            let mut rows = dump_table(&self.conn, &format!("SELECT * FROM {table}"))?;
            rows.sort_by_key(|a| a.to_string());
            state.insert(table.to_string(), Value::Array(rows));
        }
        let json = serde_json::to_string(&state)?;
        let mut hasher = Sha256::new();
        hasher.update(json.as_bytes());
        Ok(hex::encode(hasher.finalize()))
    }

    /// Borra las proyecciones y las reconstruye desde el log.
    /// Sirve para comprobar que el log basta para recuperar todo.
    pub fn rebuild(&mut self) -> Result<()> {
        let events = self.all_events()?;
        let tx = self.conn.transaction()?;
        for &table in PROJECTION_TABLES {
            tx.execute(&format!("DELETE FROM {table}"), [])?;
        }
        crate::db::migrations::seed_default_units(&tx)?;
        tx.execute("UPDATE events SET applied = 0", [])?;
        for event in &events {
            projections::apply(&tx, event)?;
            tx.execute(
                "UPDATE events SET applied = 1 WHERE id = ?1",
                params![event.id],
            )?;
        }
        tx.commit()?;
        Ok(())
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

fn dump_table(conn: &Connection, sql: &str) -> Result<Vec<Value>> {
    use rusqlite::types::ValueRef;

    let mut stmt = conn.prepare(sql)?;
    let columns: Vec<String> = stmt.column_names().map(|c| c.to_string()).collect();
    let mut rows = stmt.query([])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        let mut object = serde_json::Map::new();
        for (index, name) in columns.iter().enumerate() {
            let value = match row.get_ref(index)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(v) => Value::from(v),
                ValueRef::Real(v) => Value::from(v),
                ValueRef::Text(v) => Value::from(String::from_utf8_lossy(v).to_string()),
                ValueRef::Blob(_) => Value::Null,
            };
            object.insert(name.clone(), value);
        }
        out.push(Value::Object(object));
    }
    Ok(out)
}

impl From<Error> for String {
    fn from(value: Error) -> Self {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::FixedClock;
    use serde_json::json;

    #[test]
    fn emit_batch_aplica_multiples_eventos_en_orden() {
        // R66: tienda y actor quedan registrados
        let clock = Arc::new(FixedClock::new(1700000000000));
        let mut store = Store::open_memory_with_clock("Caja 1", clock).unwrap();

        let events = vec![
            NewEvent::new(
                "customer.upsert",
                json!({"customer": {"id": "c1", "name": "Juan"}}),
            ),
            NewEvent::new(
                "customer.upsert",
                json!({"customer": {"id": "c2", "name": "Pedro"}}),
            ),
        ];

        let emitted = store.emit_batch(Some("usr_admin"), events).unwrap();
        assert_eq!(emitted.len(), 2);
        assert_eq!(store.event_count().unwrap(), 2);
        assert_eq!(emitted[0].actor_id, "usr_admin");
        assert_eq!(emitted[1].actor_id, "usr_admin");
        assert_eq!(emitted[0].store_id, store.store_id);
    }

    #[test]
    fn falla_en_segundo_evento_de_batch_no_guarda_ningun_evento() {
        // B3, B13: atomicidad completa del lote
        let clock = Arc::new(FixedClock::new(1700000000000));
        let mut store = Store::open_memory_with_clock("Caja 2", clock).unwrap();

        assert_eq!(store.event_count().unwrap(), 0);

        let events = vec![
            NewEvent::new(
                "customer.upsert",
                json!({"customer": {"id": "c1", "name": "Juan"}}),
            ),
            // El segundo evento falla porque la proyección de stock.received exige product_id
            NewEvent::new("stock.received", json!({"delta_milli": 1000})),
        ];

        let result = store.emit_batch(Some("usr_1"), events);
        assert!(result.is_err(), "El lote con evento inválido debe fallar");

        // Atomicidad: 0 eventos deben haber quedado persistidos
        assert_eq!(
            store.event_count().unwrap(),
            0,
            "No debe guardarse ningún evento si el lote falla"
        );
    }

    #[test]
    fn sale_completed_asigna_folio_y_sale_number_secuenciales() {
        // R26: folio y correlativo automáticos
        let clock = Arc::new(FixedClock::new(1700000000000));
        let mut store = Store::open_memory_with_clock("Caja 3", clock).unwrap();

        let sale_payload = json!({
            "sale": {
                "id": "s1",
                "device_id": "Caja 3",
                "created_at": 1700000000000i64,
                "subtotal_cents": 1000,
                "discount_cents": 0,
                "total_cents": 1000,
                "paid_cents": 1000,
                "change_cents": 0,
                "payment_method": "efectivo",
                "customer_id": null,
                "note": ""
            },
            "items": []
        });

        let emitted = store.emit("sale.completed", sale_payload).unwrap();
        assert_eq!(emitted.payload["sale_number"], 1);
        assert_eq!(
            emitted.payload["folio"],
            format!("{}-00001", store.short_code)
        );
    }

    #[test]
    fn evento_con_hash_alterado_es_rechazado_por_integridad() {
        // B10: verificación de integridad criptográfica
        let mut store_a = Store::open_memory("Nodo A").unwrap();
        let mut store_b = Store::open_memory("Nodo B").unwrap();

        let ev = store_a
            .emit(
                "customer.upsert",
                json!({"customer": {"id": "c1", "name": "Original"}}),
            )
            .unwrap();

        let mut tampered = ev.clone();
        tampered.hash = "deadbeef12345678deadbeef12345678deadbeef12345678deadbeef12345678".into();

        let res = store_b.import(&[tampered]);
        assert!(res.is_err(), "Evento con hash alterado debe ser rechazado");
        assert_eq!(
            store_b.event_count().unwrap(),
            0,
            "No debe aplicarse ningún evento adulterado"
        );
    }

    #[test]
    fn conflicto_de_secuencia_con_id_distinto_se_registra_en_event_conflicts() {
        // B11: detección de bifurcaciones sin descartar en silencio
        let mut store_a = Store::open_memory("Nodo A").unwrap();
        let mut store_b = Store::open_memory("Nodo B").unwrap();

        let ev1 = store_a
            .emit(
                "customer.upsert",
                json!({"customer": {"id": "c1", "name": "Cliente 1"}}),
            )
            .unwrap();

        // Aplicamos ev1 en Nodo B
        let report1 = store_b.import_report(std::slice::from_ref(&ev1)).unwrap();
        assert_eq!(report1.applied, 1);
        assert_eq!(report1.duplicates, 0);
        assert_eq!(report1.conflicts, 0);

        // Creamos un evento conflictivo con la MISMA (device_id, seq) pero diferente id
        let conflict_payload = json!({"customer": {"id": "c1", "name": "Bifurcación"}});
        let conflict_payload_json = serde_json::to_string(&conflict_payload).unwrap();
        let conflict_hash = hash_event(
            &ev1.prev_hash,
            &ev1.device_id,
            ev1.seq,
            &ev1.kind,
            &conflict_payload_json,
        );

        let conflict_ev = Event {
            id: Uuid::now_v7().to_string(),
            device_id: ev1.device_id.clone(),
            store_id: ev1.store_id.clone(),
            seq: ev1.seq,
            hlc: ev1.hlc.clone(),
            kind: ev1.kind.clone(),
            schema_ver: ev1.schema_ver,
            actor_id: ev1.actor_id.clone(),
            payload: conflict_payload,
            prev_hash: ev1.prev_hash.clone(),
            hash: conflict_hash,
            created_at: ev1.created_at,
        };

        let report2 = store_b
            .import_report(std::slice::from_ref(&conflict_ev))
            .unwrap();
        assert_eq!(report2.applied, 0);
        assert_eq!(report2.duplicates, 0);
        assert_eq!(report2.conflicts, 1);

        // Verificamos que se haya registrado en la tabla event_conflicts
        let count: i64 = store_b
            .conn
            .query_row(
                "SELECT COUNT(*) FROM event_conflicts WHERE device_id = ?1 AND seq = ?2 AND incoming_id = ?3",
                params![conflict_ev.device_id, conflict_ev.seq, conflict_ev.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            count, 1,
            "El conflicto debe estar registrado en la tabla event_conflicts"
        );
    }

    #[test]
    fn serializacion_canonica_produce_mismo_hash_independiente_del_orden_de_llaves() {
        // B10: serde_json sin preserve_order asegura orden de llaves estable alfabético
        let mut map_a = serde_json::Map::new();
        map_a.insert("zeta".to_string(), json!(10));
        map_a.insert("alfa".to_string(), json!("primero"));

        let mut map_b = serde_json::Map::new();
        map_b.insert("alfa".to_string(), json!("primero"));
        map_b.insert("zeta".to_string(), json!(10));

        let str_a = serde_json::to_string(&Value::Object(map_a)).unwrap();
        let str_b = serde_json::to_string(&Value::Object(map_b)).unwrap();

        assert_eq!(str_a, str_b);
        assert_eq!(
            hash_event("prev", "dev1", 1, "test.kind", &str_a),
            hash_event("prev", "dev1", 1, "test.kind", &str_b)
        );
    }
}
