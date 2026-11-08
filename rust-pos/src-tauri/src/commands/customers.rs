//! Comandos de customers.

use super::prelude::*;
use super::require_session;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PaymentInput {
    customer_id: String,
    amount_cents: i64,
    method: String,
    note: String,
}

#[tauri::command]
pub(crate) fn list_customers(
    state: State<'_, Arc<AppState>>,
    query: String,
) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(queries::list_customers(&store.conn, &query)?))
}

#[tauri::command]
pub(crate) fn save_customer(
    state: State<'_, Arc<AppState>>,
    input: CustomerInput,
) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::upsert_customer(&actor, &mut store, input)?)
}

#[tauri::command]
pub(crate) fn add_payment(
    state: State<'_, Arc<AppState>>,
    input: PaymentInput,
) -> Result<Value, String> {
    do_add_payment(&state, input)
}

fn do_add_payment(state: &AppState, input: PaymentInput) -> Result<Value, String> {
    let actor = current_actor(state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::add_payment(
        &actor,
        &mut store,
        &input.customer_id,
        input.amount_cents,
        &input.method,
        &input.note,
    )?)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LoanInput {
    customer_id: String,
    amount_cents: i64,
    due_at: Option<i64>,
    note: String,
    from_cash: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LoanPaymentInput {
    loan_id: String,
    amount_cents: i64,
    method: String,
    note: String,
    to_cash: bool,
}

#[tauri::command]
pub(crate) fn list_loans(
    state: State<'_, Arc<AppState>>,
    customer_id: Option<String>,
) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(queries::list_loans(
        &store.conn,
        customer_id.as_deref(),
        store.clock.now_ms()
    )?))
}

#[tauri::command]
pub(crate) fn loan_detail(state: State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(queries::loan_detail(
        &store.conn,
        &id,
        store.clock.now_ms()
    )?))
}

#[tauri::command]
pub(crate) fn loan_totals(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(queries::loan_totals(&store.conn, store.clock.now_ms())?)
}

#[tauri::command]
#[allow(deprecated)]
pub(crate) fn grant_loan(
    state: State<'_, Arc<AppState>>,
    input: LoanInput,
) -> Result<Value, String> {
    do_grant_loan(&state, input)
}

#[allow(deprecated)]
fn do_grant_loan(state: &AppState, input: LoanInput) -> Result<Value, String> {
    let actor = current_actor(state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::grant_loan(
        &actor,
        &mut store,
        &input.customer_id,
        input.amount_cents,
        input.due_at,
        &input.note,
        input.from_cash,
    )?)
}

#[tauri::command]
#[allow(deprecated)]
pub(crate) fn add_loan_payment(
    state: State<'_, Arc<AppState>>,
    input: LoanPaymentInput,
) -> Result<Value, String> {
    do_add_loan_payment(&state, input)
}

#[allow(deprecated)]
fn do_add_loan_payment(state: &AppState, input: LoanPaymentInput) -> Result<Value, String> {
    let actor = current_actor(state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::add_loan_payment(
        &actor,
        &mut store,
        &input.loan_id,
        input.amount_cents,
        &input.method,
        &input.note,
        input.to_cash,
    )?)
}
