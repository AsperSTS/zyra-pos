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
    filter: Option<String>,
) -> Result<Value, String> {
    do_list_products(&state, query, all, limit, cursor, filter)
}

fn do_list_products(
    state: &AppState,
    query: Option<String>,
    all: Option<bool>,
    limit: Option<i64>,
    cursor: Option<String>,
    filter: Option<String>,
) -> Result<Value, String> {
    require_session(state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    let (c_name, c_id) = parse_catalog_cursor(cursor.as_deref());
    let lim = limit.unwrap_or(50).clamp(1, 500);
    let q = query.unwrap_or_default();
    let stock_filter = queries::StockFilter::parse(filter.as_deref());
    let page = queries::list_products_filtered(
        &store.conn,
        &q,
        all.unwrap_or(false),
        stock_filter,
        lim,
        c_name.zip(c_id),
    )?;
    Ok(json!(page))
}

/// Totales de inventario de todo el catálogo activo.
#[tauri::command]
pub(crate) fn inventory_summary(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(queries::inventory_summary(&store.conn)?)
}

fn parse_catalog_cursor(cursor: Option<&str>) -> (Option<&str>, Option<&str>) {
    match cursor.and_then(|c| c.split_once('\t')) {
        Some((name, id)) => (Some(name), Some(id)),
        None => (None, None),
    }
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
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::upsert_product(&actor, &mut store, input)?)
}

#[tauri::command]
pub(crate) fn add_stock(
    state: State<'_, Arc<AppState>>,
    input: StockInput,
) -> Result<Value, String> {
    do_add_stock(&state, input)
}

fn do_add_stock(state: &AppState, input: StockInput) -> Result<Value, String> {
    let actor = current_actor(state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::add_stock(
        &actor,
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
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::receive_stock(&actor, &mut store, input)?)
}

#[tauri::command]
pub(crate) fn loss_stock(
    state: State<'_, Arc<AppState>>,
    input: LossStockInput,
) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::loss_stock(&actor, &mut store, input)?)
}

#[tauri::command]
pub(crate) fn adjust_stock(
    state: State<'_, Arc<AppState>>,
    input: AdjustStockInput,
) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::adjust_stock(&actor, &mut store, input)?)
}

#[tauri::command]
pub(crate) fn change_price(
    state: State<'_, Arc<AppState>>,
    product_id: String,
    price_cents: i64,
    strategy: String,
    reason: String,
) -> Result<Value, String> {
    do_change_price(&state, &product_id, price_cents, &strategy, &reason)
}

fn do_change_price(
    state: &AppState,
    product_id: &str,
    price_cents: i64,
    strategy: &str,
    reason: &str,
) -> Result<Value, String> {
    let actor = current_actor(state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::change_price(
        &actor,
        &mut store,
        product_id,
        price_cents,
        strategy,
        reason,
    )?)
}

#[tauri::command]
pub(crate) fn cancel_pending_price(
    state: State<'_, Arc<AppState>>,
    product_id: String,
) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::cancel_pending_price(&actor, &mut store, &product_id)?)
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
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::resolve_code_conflict(
        &actor,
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
