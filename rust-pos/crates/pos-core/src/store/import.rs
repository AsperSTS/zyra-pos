//! Importación de eventos de otros equipos: verifica hash, detecta conflictos de secuencia (B10, B11).

use super::*;

/// Reporte detallado del resultado de importación de eventos remotos (B10, B11).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImportReport {
    pub applied: usize,
    pub duplicates: usize,
    pub conflicts: usize,
    pub quarantined: usize,
}

impl Store {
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
}
