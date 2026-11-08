//! Operaciones de gastos del negocio (T2.7).

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::{self, Actor, Permission};
use crate::error::{CoreError, Result};
use crate::events::payloads::{ExpenseRecordedPayload, ExpenseVoidedPayload};
use crate::events::{EventKind, NewEvent};
use crate::money::Cents;
use crate::store::Store;
use crate::text::upper;

pub const EXPENSE_CATEGORIES: &[&str] = &[
    "Renta",
    "Compras",
    "Servicios",
    "Empleados",
    "Transporte",
    "Mantenimiento",
    "Otro",
];

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ExpenseInput {
    pub description: String,
    pub amount_cents: i64,
    pub category: Option<String>,
    pub recipient: Option<String>,
}

pub fn add_expense(actor: &Actor, store: &mut Store, input: ExpenseInput) -> Result<Value> {
    auth::require(actor, Permission::RegistrarGasto, store.clock.now_ms())?;

    let description = upper(&input.description);
    if description.trim().is_empty() {
        return Err(CoreError::msg("Escriba en qué se gastó."));
    }
    if input.amount_cents <= 0 {
        return Err(CoreError::msg("El monto debe ser mayor a cero."));
    }

    let cat_input = input.category.unwrap_or_else(|| "Otro".to_string());
    let category = if EXPENSE_CATEGORIES.contains(&cat_input.as_str()) {
        cat_input
    } else {
        "Otro".to_string()
    };

    let expense_id = format!("exp_{}", Uuid::now_v7());
    let event = NewEvent {
        kind: EventKind::ExpenseRecorded.into(),
        payload: serde_json::to_value(ExpenseRecordedPayload {
            expense_id: expense_id.clone(),
            session_id: None,
            category: category.clone(),
            amount_cents: Cents(input.amount_cents),
            description: description.clone(),
            recipient: Some(input.recipient.unwrap_or_default()),
        })?,
    };

    store.emit_batch(Some(&actor.user_id), vec![event])?;
    Ok(json!({
        "expenseId": expense_id,
        "id": expense_id,
        "description": description,
        "amountCents": input.amount_cents,
        "category": category,
    }))
}

pub fn delete_expense(
    actor: &Actor,
    store: &mut Store,
    expense_id: &str,
    reason: Option<String>,
) -> Result<Value> {
    auth::require(actor, Permission::RegistrarGasto, store.clock.now_ms())?;

    let exists: Option<(String, i64, String, i64)> = store
        .conn
        .query_row(
            "SELECT description, amount_cents, category, voided FROM expenses WHERE id = ?1",
            params![expense_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;

    let (desc, amount_cents, category, _voided) = match exists {
        Some((_, _, _, 1)) | None => return Err(CoreError::msg("Ese gasto ya no existe.")),
        Some(t) => t,
    };

    let reason_str = reason.unwrap_or_else(|| "Gasto cancelado".to_string());

    let event = NewEvent {
        kind: EventKind::ExpenseVoided.into(),
        payload: serde_json::to_value(ExpenseVoidedPayload {
            expense_id: expense_id.to_string(),
            reason: reason_str,
            voided_by: actor.user_id.clone(),
            description: desc,
            amount_cents: Cents(amount_cents),
            category,
        })?,
    };

    store.emit_batch(Some(&actor.user_id), vec![event])?;
    Ok(json!({
        "expenseId": expense_id,
        "id": expense_id,
        "voided": true,
    }))
}
