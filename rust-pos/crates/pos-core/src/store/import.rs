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
        verify_batch_integrity(events)?;

        let mut sorted = events.to_vec();
        sorted.sort_by(|a, b| a.hlc.cmp(&b.hlc).then_with(|| a.id.cmp(&b.id)));

        let mut applied = Vec::new();
        let mut report = ImportReport::default();
        let now = self.clock.now_ms();
        let tx = self.conn.transaction()?;

        for event in &sorted {
            self.hlc.observe(&event.hlc, now);

            if must_quarantine(&tx, event)? {
                quarantine_event(&tx, event, now, "device_revoked")?;
                report.quarantined += 1;
                continue;
            }

            if check_prev_hash_mismatch(&tx, event, events)? {
                let accepted = tx
                    .query_row(
                        "SELECT 1 FROM quarantine_resolutions WHERE quarantine_id = ?1 AND action = 'apply'
                         UNION
                         SELECT 1 FROM quarantine WHERE quarantine_id = ?1 AND status = 'accepted'",
                        params![event.id],
                        |_| Ok(true),
                    )
                    .optional()?
                    .unwrap_or(false);
                if !accepted {
                    quarantine_event(&tx, event, now, "hash_chain_broken")?;
                    report.quarantined += 1;
                    continue;
                }
            }

            match check_sequence(&tx, event, now)? {
                SeqCheck::Duplicate => report.duplicates += 1,
                SeqCheck::Conflict => report.conflicts += 1,
                SeqCheck::New => {
                    insert_event(&tx, event, &serde_json::to_string(&event.payload)?)?;
                    projections::apply(&tx, event)?;
                    applied.push(event.clone());
                }
            }
        }

        meta_set(&tx, "last_hlc", &self.hlc.encode())?;
        tx.commit()?;

        report.applied = applied.len();
        Ok((report, applied))
    }
}

/// Resultado de comparar un evento entrante con lo que ya hay en `(device_id, seq)`.
enum SeqCheck {
    New,
    Duplicate,
    Conflict,
}

/// Verificación de integridad criptográfica de todo el lote (B10).
fn verify_batch_integrity(events: &[Event]) -> Result<()> {
    for event in events {
        let payload_json = serde_json::to_string(&event.payload)?;
        let expected = hash_event(
            &event.prev_hash,
            &event.device_id,
            event.seq,
            &event.kind,
            &payload_json,
        );
        if event.hash != expected {
            return Err(Error::msg(format!(
                "error de integridad: hash del evento {} no coincide",
                event.id
            )));
        }
    }
    Ok(())
}

/// R62: un evento de un equipo revocado va a cuarentena, salvo que el dueño ya lo aceptó
/// o sea el propio evento de revocación.
fn must_quarantine(tx: &rusqlite::Transaction<'_>, event: &Event) -> Result<bool> {
    let accepted = tx
        .query_row(
            "SELECT 1 FROM quarantine_resolutions WHERE quarantine_id = ?1 AND action = 'apply'
             UNION
             SELECT 1 FROM quarantine WHERE quarantine_id = ?1 AND status = 'accepted'",
            params![event.id],
            |_| Ok(true),
        )
        .optional()?
        .unwrap_or(false);
    let revoked = tx
        .query_row(
            "SELECT 1 FROM device_revocations WHERE device_id = ?1",
            params![event.device_id],
            |_| Ok(true),
        )
        .optional()?
        .unwrap_or(false);
    Ok(!accepted && revoked && event.kind != EventKind::DeviceRevoked.as_str())
}

fn quarantine_event(
    tx: &rusqlite::Transaction<'_>,
    event: &Event,
    now: i64,
    reason: &str,
) -> Result<()> {
    let event_json = serde_json::to_string(event)?;
    tx.execute(
        "INSERT OR IGNORE INTO quarantine
            (quarantine_id, device_id, reason, quarantined_at, status, resolution_note, event_json)
         VALUES (?1, ?2, ?3, ?4, 'quarantined', '', ?5)",
        params![event.id, event.device_id, reason, now, event_json],
    )?;
    Ok(())
}

/// B10 / B27: verifica que para `seq > 1`, `prev_hash` coincida exactamente con el `hash` de `seq - 1`
/// del mismo `device_id` en el lote o en la base. Si difiere, devuelve `true` (debe ir a cuarentena).
fn check_prev_hash_mismatch(
    tx: &rusqlite::Transaction<'_>,
    event: &Event,
    batch: &[Event],
) -> Result<bool> {
    if event.seq <= 1 {
        return Ok(false);
    }
    // 1. Buscar evento anterior en el mismo lote
    if let Some(prev) = batch
        .iter()
        .find(|e| e.device_id == event.device_id && e.seq == event.seq - 1)
    {
        return Ok(prev.hash != event.prev_hash);
    }
    // 2. Buscar evento anterior en la base de datos
    let db_hash: Option<String> = tx
        .query_row(
            "SELECT hash FROM events WHERE device_id = ?1 AND seq = ?2",
            params![event.device_id, event.seq - 1],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(hash) = db_hash {
        return Ok(hash != event.prev_hash);
    }
    Ok(false)
}

/// B11: detecta repetidos y bifurcaciones. Una bifurcación (mismo `(device_id, seq)`, otro id) se registra.
fn check_sequence(tx: &rusqlite::Transaction<'_>, event: &Event, now: i64) -> Result<SeqCheck> {
    let existing: Option<String> = tx
        .query_row(
            "SELECT id FROM events WHERE device_id = ?1 AND seq = ?2",
            params![event.device_id, event.seq],
            |row| row.get(0),
        )
        .optional()?;
    let Some(existing_id) = existing else {
        return Ok(SeqCheck::New);
    };
    if existing_id == event.id {
        return Ok(SeqCheck::Duplicate);
    }
    tx.execute(
        "INSERT INTO event_conflicts
            (id, device_id, seq, existing_id, incoming_id, detected_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            Uuid::now_v7().to_string(),
            event.device_id,
            event.seq,
            existing_id,
            event.id,
            now,
        ],
    )?;
    Ok(SeqCheck::Conflict)
}
