//! Comandos de cash.

use super::prelude::*;
use super::{require_permission, require_session};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CashOpenInput {
    opening_cents: i64,
    note: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CashCloseInput {
    counted_cents: Option<i64>,
    note: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CashMoveInput {
    kind: String,
    amount_cents: i64,
    reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExpenseInput {
    category: String,
    amount_cents: i64,
    note: String,
}

#[tauri::command]
pub(crate) fn cash_status(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(queries::cash_status(&store.conn, &store.device_id)?)
}

#[tauri::command]
pub(crate) fn list_cash_closes(
    state: State<'_, Arc<AppState>>,
    limit: Option<i64>,
) -> Result<Value, String> {
    require_permission(&state, pos_core::Permission::VerCortes)?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(pos_core::queries::list_cash_closes(
        &store.conn,
        limit.unwrap_or(20)
    )?))
}

#[tauri::command]
pub(crate) fn combined_cash_status(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    require_permission(&state, pos_core::Permission::VerCortes)?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(pos_core::queries::combined_cash_status(&store.conn)?)
}

#[tauri::command]
pub(crate) fn open_cash(
    state: State<'_, Arc<AppState>>,
    input: CashOpenInput,
) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::open_cash(
        &actor,
        &mut store,
        input.opening_cents,
        &input.note,
    )?)
}

#[tauri::command]
pub(crate) fn close_cash(
    state: State<'_, Arc<AppState>>,
    input: CashCloseInput,
) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::close_cash(
        &actor,
        &mut store,
        input.counted_cents.map(pos_core::Cents),
        &input.note,
    )?)
}

#[tauri::command]
pub(crate) fn add_cash_move(
    state: State<'_, Arc<AppState>>,
    input: CashMoveInput,
) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::add_cash_move(
        &actor,
        &mut store,
        &input.kind,
        input.amount_cents,
        &input.reason,
    )?)
}

#[tauri::command]
pub(crate) fn add_expense(
    state: State<'_, Arc<AppState>>,
    input: ExpenseInput,
) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::add_expense(
        &actor,
        &mut store,
        &input.category,
        input.amount_cents,
        &input.note,
    )?)
}

#[tauri::command]
pub(crate) fn report(state: State<'_, Arc<AppState>>, from: i64, to: i64) -> Result<Value, String> {
    require_permission(&state, pos_core::Permission::VerReportes)?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(queries::report(&store.conn, from, to)?)
}
