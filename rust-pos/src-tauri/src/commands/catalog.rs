//! Comandos de catalog.

use super::prelude::*;
use super::require_session;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StockInput {
    product_id: String,
    delta_milli: i64,
    reason: String,
    note: String,
}

#[tauri::command]
pub(crate) fn list_products(
    state: State<'_, Arc<AppState>>,
    query: Option<String>,
    all: Option<bool>,
    limit: Option<i64>,
    cursor: Option<String>,
) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    let q = query.unwrap_or_default();
    let include_inactive = all.unwrap_or(false);
    let lim = limit.unwrap_or(50).clamp(1, 500);
    let (c_name, c_id) = match cursor.as_deref() {
        Some(c) => match c.split_once('\t') {
            Some((name, id)) => (Some(name), Some(id)),
            None => (None, None),
        },
        None => (None, None),
    };
    Ok(json!(queries::list_products_cursor(
        &store.conn,
        &q,
        include_inactive,
        lim,
        c_name,
        c_id,
    )?))
}

#[tauri::command]
pub(crate) fn find_product(state: State<'_, Arc<AppState>>, code: String) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(queries::find_product(&store.conn, &code)?))
}

#[tauri::command]
pub(crate) fn matches_by_code(
    state: State<'_, Arc<AppState>>,
    code: String,
) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(queries::matches_by_code(&store.conn, &code)?))
}

#[tauri::command]
pub(crate) fn save_product(
    state: State<'_, Arc<AppState>>,
    input: ProductInput,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::upsert_product(
        &current_actor(&state)?,
        &mut store,
        input,
    )?)
}

#[tauri::command]
pub(crate) fn add_stock(
    state: State<'_, Arc<AppState>>,
    input: StockInput,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::add_stock(
        &current_actor(&state)?,
        &mut store,
        &input.product_id,
        input.delta_milli,
        &input.reason,
        &input.note,
    )?)
}

#[tauri::command]
pub(crate) fn receive_stock(
    state: State<'_, Arc<AppState>>,
    input: ReceiveStockInput,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::receive_stock(
        &current_actor(&state)?,
        &mut store,
        input,
    )?)
}

#[tauri::command]
pub(crate) fn loss_stock(
    state: State<'_, Arc<AppState>>,
    input: LossStockInput,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::loss_stock(&current_actor(&state)?, &mut store, input)?)
}

#[tauri::command]
pub(crate) fn adjust_stock(
    state: State<'_, Arc<AppState>>,
    input: AdjustStockInput,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::adjust_stock(
        &current_actor(&state)?,
        &mut store,
        input,
    )?)
}

#[tauri::command]
pub(crate) fn change_price(
    state: State<'_, Arc<AppState>>,
    product_id: String,
    price_cents: i64,
    strategy: String,
    reason: String,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::change_price(
        &current_actor(&state)?,
        &mut store,
        &product_id,
        price_cents,
        &strategy,
        &reason,
    )?)
}

#[tauri::command]
pub(crate) fn cancel_pending_price(
    state: State<'_, Arc<AppState>>,
    product_id: String,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::cancel_pending_price(
        &current_actor(&state)?,
        &mut store,
        &product_id,
    )?)
}

#[tauri::command]
pub(crate) fn list_stock_moves(
    state: State<'_, Arc<AppState>>,
    product_id: Option<String>,
    limit: i64,
) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(pos_core::queries::list_stock_moves(
        &store.conn,
        product_id.as_deref(),
        limit
    )?))
}

#[tauri::command]
pub(crate) fn list_price_changes(
    state: State<'_, Arc<AppState>>,
    product_id: Option<String>,
    limit: i64,
) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(pos_core::queries::list_price_changes(
        &store.conn,
        product_id.as_deref(),
        limit
    )?))
}

#[tauri::command]
pub(crate) fn list_code_conflicts(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(pos_core::queries::list_code_conflicts(&store.conn)?))
}

#[tauri::command]
pub(crate) fn resolve_code_conflict(
    state: State<'_, Arc<AppState>>,
    barcode: String,
    chosen_product_id: String,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::resolve_code_conflict(
        &current_actor(&state)?,
        &mut store,
        &barcode,
        &chosen_product_id,
    )?)
}

#[tauri::command]
pub(crate) fn list_units(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(pos_core::queries::list_units(&store.conn)?))
}

#[tauri::command]
pub(crate) fn assign_internal_ean13(
    state: State<'_, Arc<AppState>>,
    product_id: String,
) -> Result<String, AppError> {
    let actor = current_actor(&state)?;
    let mut store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    labels::assign_product_internal_ean13(&actor, &mut store, &product_id)
        .map_err(AppError::internal)
}
