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
                quarantine_event(&tx, event, now)?;
                report.quarantined += 1;
                continue;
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
            "SELECT 1 FROM quarantine WHERE quarantine_id = ?1 AND status = 'accepted'",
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

fn quarantine_event(tx: &rusqlite::Transaction<'_>, event: &Event, now: i64) -> Result<()> {
    let event_json = serde_json::to_string(event)?;
    tx.execute(
        "INSERT OR IGNORE INTO quarantine
            (quarantine_id, device_id, reason, quarantined_at, status, resolution_note)
         VALUES (?1, ?2, 'device_revoked', ?3, 'quarantined', ?4)",
        params![event.id, event.device_id, now, event_json],
    )?;
    Ok(())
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
