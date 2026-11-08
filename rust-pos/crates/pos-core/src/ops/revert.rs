//! Revertir cambios (R63): emite compensaciones, nunca borra ni reescribe eventos.
//!
//! Solo el dueño, con reautenticación reciente (R60). Las ventas no se tocan:
//! se cancelan o devuelven (R29–R34a).

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{json, Map, Value};
use uuid::Uuid;

use crate::auth::{self, Actor, Permission};
use crate::error::{CoreError, Result};
use crate::events::payloads::RevertAppliedPayload;
use crate::events::{EventKind, NewEvent};
use crate::queries::revert::{preview_revert, RevertChange, RevertFilter, RevertPlan};
use crate::store::Store;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RevertInput {
    #[serde(flatten)]
    pub filter: RevertFilter,
    pub reason: String,
}

/// Vista previa para la UI. Exige el mismo permiso que revertir (R63).
pub fn preview_revert_changes(
    actor: &Actor,
    store: &Store,
    filter: &RevertFilter,
) -> Result<RevertPlan> {
    auth::require(actor, Permission::Revertir, store.clock.now_ms())?;
    preview_revert(store, filter)
}

/// R63: emite las compensaciones y el evento `revert.applied` en un solo lote.
pub fn revert_changes(actor: &Actor, store: &mut Store, input: RevertInput) -> Result<Value> {
    auth::require(actor, Permission::Revertir, store.clock.now_ms())?;
    let reason = input.reason.trim().to_string();
    if reason.is_empty() {
        return Err(CoreError::msg("Escribe el motivo de la reversión."));
    }

    let plan = preview_revert(store, &input.filter)?;
    if plan.changes.is_empty() {
        return Err(CoreError::msg("No hay cambios que revertir."));
    }

    let revert_id = format!("rev_{}", Uuid::now_v7());
    let reverted = plan.reverted_event_ids();
    let mut batch = compensation_events(&plan, &revert_id, &reason)?;
    let compensations = batch.len();
    batch.push(NewEvent::new(
        EventKind::RevertApplied.as_str(),
        serde_json::to_value(RevertAppliedPayload {
            revert_id: revert_id.clone(),
            target_event_id: reverted.first().cloned().unwrap_or_default(),
            compensation_event_ids: Vec::new(),
            reverted_event_ids: reverted.clone(),
            reason,
        })?,
    ));
    store.emit_batch(Some(&actor.user_id), batch)?;

    Ok(json!({
        "revert_id": revert_id,
        "reverted_events": reverted.len(),
        "compensations": compensations,
        "skipped": plan.skipped,
    }))
}

fn compensation_events(plan: &RevertPlan, revert_id: &str, reason: &str) -> Result<Vec<NewEvent>> {
    let mut events = Vec::new();
    let mut fields: BTreeMap<&str, Map<String, Value>> = BTreeMap::new();

    for change in &plan.changes {
        match change.kind.as_str() {
            "price" => events.push(price_event(change, revert_id, reason)?),
            "stock" => events.push(stock_event(change, revert_id, reason)?),
            _ => {
                fields
                    .entry(change.product_id.as_str())
                    .or_default()
                    .insert(change.field.clone(), change.restored.clone());
            }
        }
    }
    for (product_id, restored) in fields {
        events.push(NewEvent::new(
            EventKind::ProductUpdated.as_str(),
            json!({ "product_id": product_id, "fields": restored, "revert_id": revert_id }),
        ));
    }
    Ok(events)
}

fn price_event(change: &RevertChange, revert_id: &str, reason: &str) -> Result<NewEvent> {
    Ok(NewEvent::new(
        EventKind::PriceChanged.as_str(),
        json!({
            "product_id": change.product_id,
            "price_cents": change.restored,
            "old_price_cents": change.current,
            "strategy": "ALL",
            "reason": format!("Reversión: {reason}"),
            "revert_id": revert_id,
        }),
    ))
}

fn stock_event(change: &RevertChange, revert_id: &str, reason: &str) -> Result<NewEvent> {
    let current = change.current.as_i64().unwrap_or(0);
    let restored = change.restored.as_i64().unwrap_or(0);
    Ok(NewEvent::new(
        EventKind::StockAdjusted.as_str(),
        json!({
            "move_id": format!("sm_{revert_id}_{}", change.product_id),
            "product_id": change.product_id,
            "delta_milli": restored - current,
            "reason": "reversion",
            "note": format!("Reversión: {reason}"),
            "revert_id": revert_id,
        }),
    ))
}
