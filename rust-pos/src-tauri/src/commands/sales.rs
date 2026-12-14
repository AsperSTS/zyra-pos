//! Comandos de sales.

use super::prelude::*;
use super::require_session;

#[tauri::command]
pub(crate) fn create_sale(
    state: State<'_, Arc<AppState>>,
    input: SaleInput,
) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::create_sale(&actor, &mut store, input)?)
}

#[tauri::command]
pub(crate) fn cancel_sale(
    state: State<'_, Arc<AppState>>,
    id: String,
    reason: String,
) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::cancel_sale(&actor, &mut store, &id, &reason)?)
}

#[tauri::command]
pub(crate) fn quote_cart(
    state: State<'_, Arc<AppState>>,
    input: ops::QuoteCartInput,
) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(ops::quote_cart(
        &store.conn,
        &input,
        store.clock.now_ms()
    )?))
}

#[tauri::command]
pub(crate) fn save_pending_cart(
    state: State<'_, Arc<AppState>>,
    slot: i64,
    name: String,
    cart_json: String,
) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    ops::save_pending_cart(&store.conn, slot, &name, &cart_json, store.clock.now_ms())?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
pub(crate) fn get_pending_cart(
    state: State<'_, Arc<AppState>>,
    slot: i64,
) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(ops::get_pending_cart(&store.conn, slot)?))
}

#[tauri::command]
pub(crate) fn list_sales(
    state: State<'_, Arc<AppState>>,
    from: i64,
    to: i64,
    limit: Option<i64>,
    cursor: Option<String>,
) -> Result<Value, String> {
    do_list_sales(&state, from, to, limit, cursor)
}

fn do_list_sales(
    state: &AppState,
    from: i64,
    to: i64,
    limit: Option<i64>,
    cursor: Option<String>,
) -> Result<Value, String> {
    require_session(state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    let lim = limit.unwrap_or(50).clamp(1, 500);
    let (c_time, c_id) = parse_sale_cursor(cursor.as_deref());
    Ok(json!(queries::list_sales_cursor(
        &store.conn,
        from,
        to,
        lim,
        c_time,
        c_id
    )?))
}

fn parse_sale_cursor(cursor: Option<&str>) -> (Option<i64>, Option<&str>) {
    match cursor.and_then(|c| c.split_once('\t')) {
        Some((time_str, id)) => (time_str.parse::<i64>().ok(), Some(id)),
        None => (None, None),
    }
}

#[tauri::command]
pub(crate) fn get_sale(state: State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(queries::get_sale(&store.conn, &id)?))
}

#[tauri::command]
pub(crate) fn get_sale_for_return(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(queries::sale_for_return(&store.conn, &id)?)
}

#[tauri::command]
pub(crate) fn register_refund(
    state: State<'_, Arc<AppState>>,
    input: ops::RegisterRefundInput,
) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::register_refund(&actor, &mut store, input)?)
}

#[tauri::command]
pub(crate) fn list_refunds(state: State<'_, Arc<AppState>>, limit: i64) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(queries::list_refunds(&store.conn, limit)?))
}

#[tauri::command]
pub(crate) fn list_orders(
    state: State<'_, Arc<AppState>>,
    status: Option<String>,
    kind: Option<String>,
) -> Result<Vec<dto::OrderDetail>, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(pos_core::queries::list_orders(
        &store.conn,
        status.as_deref(),
        kind.as_deref(),
        500,
    )?)
}

#[tauri::command]
pub(crate) fn get_order(
    state: State<'_, Arc<AppState>>,
    order_id: String,
) -> Result<Option<dto::OrderDetail>, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(pos_core::queries::get_order(&store.conn, &order_id)?)
}

#[tauri::command]
pub(crate) fn list_orders_due_today(
    state: State<'_, Arc<AppState>>,
    start_ms: i64,
    end_ms: i64,
) -> Result<Vec<dto::OrderDetail>, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(pos_core::queries::list_orders_due_today(
        &store.conn,
        start_ms,
        end_ms,
    )?)
}

#[tauri::command]
pub(crate) fn create_order(
    state: State<'_, Arc<AppState>>,
    input: dto::CreateOrderInput,
) -> Result<dto::OrderDetail, String> {
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    let order = ops::orders::create_order(&actor, &mut store, input)?;
    notify_data_changed(&state);
    Ok(order)
}

#[tauri::command]
pub(crate) fn add_order_deposit(
    state: State<'_, Arc<AppState>>,
    input: dto::AddDepositInput,
) -> Result<(), String> {
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    ops::orders::add_deposit(&actor, &mut store, input)?;
    notify_data_changed(&state);
    Ok(())
}

#[tauri::command]
pub(crate) fn mark_order_ready(
    state: State<'_, Arc<AppState>>,
    order_id: String,
    note: Option<String>,
) -> Result<(), String> {
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    ops::orders::mark_ready(&actor, &mut store, &order_id, note)?;
    notify_data_changed(&state);
    Ok(())
}

#[tauri::command]
pub(crate) fn deliver_order(
    state: State<'_, Arc<AppState>>,
    input: dto::DeliverOrderInput,
) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    let res = ops::orders::deliver_order(&actor, &mut store, input)?;
    notify_data_changed(&state);
    Ok(res)
}

#[tauri::command]
pub(crate) fn cancel_order(
    state: State<'_, Arc<AppState>>,
    input: dto::CancelOrderInput,
) -> Result<(), String> {
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    ops::orders::cancel_order(&actor, &mut store, input)?;
    notify_data_changed(&state);
    Ok(())
}

#[tauri::command]
pub(crate) fn list_promotions(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<dto::PromotionItem>, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(pos_core::queries::list_promotions(
        &store.conn,
        store.clock.now_ms(),
    )?)
}

#[tauri::command]
pub(crate) fn create_promotion(
    state: State<'_, Arc<AppState>>,
    input: dto::CreatePromotionInput,
) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    let res = ops::promotions::create_promotion(&actor, &mut store, input)?;
    notify_data_changed(&state);
    Ok(res)
}

#[tauri::command]
pub(crate) fn end_promotion(
    state: State<'_, Arc<AppState>>,
    input: dto::EndPromotionInput,
) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    let res = ops::promotions::end_promotion(&actor, &mut store, input)?;
    notify_data_changed(&state);
    Ok(res)
}

#[tauri::command]
pub(crate) fn delete_promotion(
    state: State<'_, Arc<AppState>>,
    promo_id: String,
) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    let res = ops::promotions::delete_promotion(&actor, &mut store, promo_id)?;
    notify_data_changed(&state);
    Ok(res)
}

#[tauri::command]
pub(crate) fn set_customer_special_price(
    state: State<'_, Arc<AppState>>,
    input: dto::SetCustomerPriceInput,
) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    let res = ops::promotions::set_customer_price(&actor, &mut store, input)?;
    notify_data_changed(&state);
    Ok(res)
}
