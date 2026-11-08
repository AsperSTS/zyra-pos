//! Operaciones sobre dispositivos, revocación y cuarentena (R62).

use rusqlite::params;

use crate::auth::{self, Actor, Permission};
use crate::error::{CoreError, Error, Result};
use crate::events::payloads::{DeviceQuarantineResolvedPayload, DeviceRevokedPayload};
use crate::events::{EventKind, NewEvent};
use crate::store::Store;
use crate::Event;

/// Revoca un dispositivo. Solo el dueño puede realizar esta acción (R62).
pub fn revoke_device(
    actor: &Actor,
    store: &mut Store,
    target_device_id: &str,
    reason: &str,
) -> Result<Event> {
    if actor.role != crate::auth::Role::Owner {
        return Err(CoreError::Permission(
            "Solo el dueño puede revocar equipos.".to_string(),
        ));
    }
    let now = store.clock.now_ms();
    auth::require_at(actor, Permission::Configuracion, now)?;

    let payload = serde_json::to_value(DeviceRevokedPayload {
        device_id: target_device_id.to_string(),
        revoked_by: actor.user_id.clone(),
        reason: reason.to_string(),
        revoked_at: now,
    })?;

    let new_ev = NewEvent::new(EventKind::DeviceRevoked.as_str(), payload);
    let mut emitted = store.emit_batch(Some(&actor.user_id), vec![new_ev])?;
    emitted
        .pop()
        .ok_or_else(|| Error::msg("no se emitió el evento de revocación"))
}

/// Resuelve un evento en cuarentena: si se acepta, se incorpora al log; si se descarta, se marca rechazado (R62).
pub fn resolve_quarantine(
    actor: &Actor,
    store: &mut Store,
    quarantine_id: &str,
    accept: bool,
    note: &str,
) -> Result<Option<Event>> {
    if actor.role != crate::auth::Role::Owner {
        return Err(CoreError::Permission(
            "Solo el dueño puede resolver eventos en cuarentena.".to_string(),
        ));
    }
    let now = store.clock.now_ms();
    auth::require_at(actor, Permission::Configuracion, now)?;

    let event_json: String = store
        .conn
        .query_row(
            "SELECT event_json FROM quarantine WHERE quarantine_id = ?1 AND status = 'quarantined'",
            params![quarantine_id],
            |r| r.get(0),
        )
        .map_err(|_| Error::msg("El evento no se encuentra en cuarentena"))?;

    let new_status = if accept { "accepted" } else { "rejected" };

    store.conn.execute(
        "UPDATE quarantine SET status = ?1, resolution_note = ?2 WHERE quarantine_id = ?3",
        params![new_status, note, quarantine_id],
    )?;

    let mut accepted_event = None;
    if accept {
        let event: Event = serde_json::from_str(&event_json)?;
        store.import_applied(std::slice::from_ref(&event))?;
        accepted_event = Some(event);
    }

    let payload = serde_json::to_value(DeviceQuarantineResolvedPayload {
        quarantine_id: quarantine_id.to_string(),
        action: if accept { "apply" } else { "discard" }.to_string(),
        resolution_note: Some(note.to_string()),
    })?;
    let new_ev = NewEvent::new(EventKind::DeviceQuarantineResolved.as_str(), payload);
    store.emit_batch(Some(&actor.user_id), vec![new_ev])?;

    Ok(accepted_event)
}
