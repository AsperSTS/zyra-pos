//! Operaciones para unidades de medida (R2, R58).

use serde::{Deserialize, Serialize};

use crate::auth::{self, Actor, Permission};
use crate::error::{CoreError, Result};
use crate::events::payloads::UnitCreatedPayload;
use crate::events::{EventKind, NewEvent};
use crate::store::Store;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CreateUnitInput {
    pub id: String,
    pub name: String,
    pub symbol: Option<String>,
    pub allow_fractional: bool,
}

// R58: Unidades de medida (PZA, KG, G, L, ML, M, CM o propias del negocio)
pub fn create_unit(actor: &Actor, store: &mut Store, input: CreateUnitInput) -> Result<String> {
    auth::require(actor, Permission::EditarProducto, store.clock.now_ms())?;

    let id = input.id.trim().to_uppercase();
    if id.is_empty() {
        return Err(CoreError::msg(
            "El identificador de la unidad no puede estar vacío.",
        ));
    }
    if id.len() > 16 {
        return Err(CoreError::msg(
            "El identificador de la unidad no puede tener más de 16 caracteres.",
        ));
    }
    let name = input.name.trim();
    if name.is_empty() {
        return Err(CoreError::msg(
            "El nombre de la unidad no puede estar vacío.",
        ));
    }

    let symbol = input
        .symbol
        .as_deref()
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| id.clone());

    let payload = serde_json::to_value(UnitCreatedPayload {
        unit_id: id.clone(),
        name: name.to_string(),
        symbol,
        allow_fractional: input.allow_fractional,
    })?;

    let event = NewEvent {
        kind: EventKind::UnitCreated.into(),
        payload,
    };

    store.emit_batch(Some(&actor.user_id), vec![event])?;
    Ok(id)
}
