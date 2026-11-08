//! Shell de Tauri: expone el núcleo a la UI y arranca el servidor de la LAN.

pub mod compat;
mod discovery;
pub mod error;
pub mod labels;
mod link;
pub mod printer;
mod security;
mod server;
pub mod sync;
pub use error::AppError;
pub use sync::*;

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use pos_core::now_ms;
use pos_core::ops::{
    self, AdjustStockInput, CustomerInput, LossStockInput, ProductInput, ReceiveStockInput,
    SaleInput,
};
use pos_core::{dto, queries, seed, Actor, Store};
use rusqlite::{params, Connection};
use security::{PendingPairing, ReplayGuard};
use serde::Deserialize;
use serde_json::{json, Value};
use tauri::{Emitter, Manager, State};

pub struct AppState {
    pub store: Mutex<Store>,
    pub data_dir: PathBuf,
    pub port: u16,
    pub pairing: Mutex<Option<PendingPairing>>,
    pub replay: Mutex<ReplayGuard>,
    pub trigger: Sender<SyncTrigger>,
    /// Para avisar a la interfaz. Se fija en `setup`; en pruebas queda vacío.
    pub app: OnceLock<tauri::AppHandle>,
    /// Semáforo de conexión: ver `link::set_link`.
    pub link: Mutex<link::LinkInfo>,
    /// Equipos emparejados que se están anunciando en la red ahora mismo.
    pub online: Mutex<std::collections::HashSet<String>>,
    /// Contador de fallos consecutivos por equipo para modo apagón (R77).
    pub sync_failures: Mutex<std::collections::HashMap<String, u32>>,
    /// Usuario / actor autenticado actualmente en la terminal.
    pub current_actor: Mutex<Option<Actor>>,
}

/// Idle state for the traffic light: no network, no pairs, or waiting to connect.
pub fn idle_link(state: &AppState) -> (&'static str, String) {
    if local_ip_address::local_ip().is_err() {
        ("offline", "Sin WiFi".to_string())
    } else if paired_peer_ids(state).is_empty() {
        ("unpaired", "Sin equipos emparejados".to_string())
    } else {
        ("searching", "Buscando los equipos en la red".to_string())
    }
}

/// Recalcula el semáforo solo si está en reposo; no interrumpe una sincronización.
pub fn refresh_idle_link(state: &AppState) {
    let current = link::current(state).state;
    if matches!(
        current,
        "offline" | "unpaired" | "searching" | "away" | "new_device"
    ) {
        let (next, detail) = idle_link(state);
        link::set_link(state, next, &detail);
    }
}

/// Le avisa a la interfaz que los datos cambiaron y debe recargarse.
pub fn notify_data_changed(state: &AppState) {
    if let Some(app) = state.app.get() {
        let _ = app.emit("data-changed", ());
    }
}

/// Mantiene vivo el anuncio mDNS mientras la app esté abierta.
pub struct Announcement(#[allow(dead_code)] Option<discovery::Discovery>);

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StockInput {
    product_id: String,
    delta_milli: i64,
    reason: String,
    note: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PaymentInput {
    customer_id: String,
    amount_cents: i64,
    method: String,
    note: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CashOpenInput {
    opening_cents: i64,
    note: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CashCloseInput {
    counted_cents: Option<i64>,
    note: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CashMoveInput {
    kind: String,
    amount_cents: i64,
    reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExpenseInput {
    category: String,
    amount_cents: i64,
    note: String,
}

#[tauri::command]
fn bootstrap(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    let mut value = queries::bootstrap(&store.conn, &store.device_id)?;
    value["device"] = json!({
        "id": store.device_id,
        "name": store.device_name,
        "short_code": store.short_code,
        "events": store.event_count().map_err(|e| e.to_string())?,
        "data_dir": state.data_dir.to_string_lossy(),
    });
    value["sync"] = json!({
        "port": state.port,
        "ip": local_ip_address::local_ip().map(|ip| ip.to_string()).unwrap_or_default(),
        "peers": peers_json(&store.conn).map_err(|e| e.to_string())?,
    });
    Ok(value)
}

#[tauri::command]
fn list_products(
    state: State<'_, Arc<AppState>>,
    query: Option<String>,
    all: Option<bool>,
    limit: Option<i64>,
    cursor: Option<String>,
) -> Result<Value, String> {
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
fn find_product(state: State<'_, Arc<AppState>>, code: String) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(queries::find_product(&store.conn, &code)?))
}

#[tauri::command]
fn matches_by_code(state: State<'_, Arc<AppState>>, code: String) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(queries::matches_by_code(&store.conn, &code)?))
}

fn current_actor(state: &AppState) -> Actor {
    if let Ok(guard) = state.current_actor.lock() {
        if let Some(actor) = guard.as_ref() {
            let now = pos_core::now_ms();
            if now.saturating_sub(actor.last_seen_ms) <= pos_core::auth::SESSION_TIMEOUT_MS {
                return actor.clone();
            }
        }
    }
    Actor::system()
}

#[tauri::command]
fn needs_initial_setup(state: State<'_, Arc<AppState>>) -> Result<bool, AppError> {
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    Ok(queries::needs_initial_setup(&store.conn)?)
}

#[tauri::command]
fn initial_setup(
    state: State<'_, Arc<AppState>>,
    input: ops::InitialSetupInput,
) -> Result<dto::AuthUser, AppError> {
    let mut store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    let actor = ops::setup_business(&mut store, input)?;
    *state.current_actor.lock().unwrap() = Some(actor.clone());
    Ok(dto::AuthUser {
        id: actor.user_id.clone(),
        name: actor.name.clone(),
        username: actor.user_id.clone(),
        role: actor.role.as_str().to_string(),
    })
}

#[tauri::command]
fn list_login_users(state: State<'_, Arc<AppState>>) -> Result<Vec<dto::AuthUser>, AppError> {
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    let users = queries::list_users(&store.conn)?;
    let list = users
        .into_iter()
        .filter(|u| u.active)
        .map(|u| dto::AuthUser {
            id: u.id,
            name: u.name,
            username: u.username,
            role: u.role,
        })
        .collect();
    Ok(list)
}

#[tauri::command]
fn login(
    state: State<'_, Arc<AppState>>,
    username: String,
    pin: String,
) -> Result<dto::AuthUser, AppError> {
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    let now = pos_core::now_ms();
    pos_core::auth::ensure_login_attempts_table(&store.conn)?;

    // R50: verificar bloqueo por intentos fallidos
    let failures = pos_core::auth::recent_failures(&store.conn, &username, now)?;
    if failures >= 5 {
        return Err(AppError::new(
            "account_locked",
            "Cuenta bloqueada temporalmente por 5 intentos fallidos. Espere 5 minutos.",
        ));
    }

    let user = queries::get_user_by_username(&store.conn, &username)?
        .or_else(|| {
            queries::get_user_by_id(&store.conn, &username)
                .ok()
                .flatten()
        })
        .ok_or_else(|| AppError::new("user_not_found", "Usuario no encontrado."))?;

    if !user.active {
        return Err(AppError::new(
            "account_inactive",
            "La cuenta se encuentra inactiva.",
        ));
    }

    if !pos_core::auth::verify_pin(&pin, &user.pin_hash) {
        let _ = pos_core::auth::record_login_attempt(&store.conn, &user.username, false, now);
        return Err(AppError::new("invalid_pin", "PIN incorrecto."));
    }

    let _ = pos_core::auth::record_login_attempt(&store.conn, &user.username, true, now);
    let role = match user.role.to_lowercase().as_str() {
        "owner" | "dueño" => pos_core::auth::Role::Owner,
        "admin" | "administrador" => pos_core::auth::Role::Admin,
        _ => pos_core::auth::Role::Cashier,
    };
    let actor = Actor::new(&user.id, &user.name, role, now).with_step_up(now);
    *state.current_actor.lock().unwrap() = Some(actor);

    Ok(dto::AuthUser {
        id: user.id,
        name: user.name,
        username: user.username,
        role: user.role,
    })
}

#[tauri::command]
fn logout(state: State<'_, Arc<AppState>>) -> Result<(), AppError> {
    *state.current_actor.lock().unwrap() = None;
    Ok(())
}

#[tauri::command]
fn current_session(state: State<'_, Arc<AppState>>) -> Result<Option<dto::AuthUser>, AppError> {
    let guard = state.current_actor.lock().unwrap();
    let now = pos_core::now_ms();
    if let Some(actor) = guard.as_ref() {
        if now.saturating_sub(actor.last_seen_ms) > pos_core::auth::SESSION_TIMEOUT_MS {
            return Ok(None);
        }
        return Ok(Some(dto::AuthUser {
            id: actor.user_id.clone(),
            name: actor.name.clone(),
            username: actor.user_id.clone(),
            role: actor.role.as_str().to_string(),
        }));
    }
    Ok(None)
}

#[tauri::command]
fn reauth_step_up(state: State<'_, Arc<AppState>>, pin: String) -> Result<(), AppError> {
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    let mut guard = state.current_actor.lock().unwrap();
    let actor = guard
        .as_mut()
        .ok_or_else(|| AppError::new("unauthorized", "Inicie sesión primero."))?;
    let user = queries::get_user_by_id(&store.conn, &actor.user_id)?
        .ok_or_else(|| AppError::new("user_not_found", "Usuario no encontrado."))?;

    if !pos_core::auth::verify_pin(&pin, &user.pin_hash) {
        return Err(AppError::new(
            "invalid_pin",
            "PIN de reautenticación incorrecto.",
        ));
    }

    let now = pos_core::now_ms();
    actor.renew_step_up(now);
    actor.touch(now);
    Ok(())
}

#[tauri::command]
fn save_product(state: State<'_, Arc<AppState>>, input: ProductInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::upsert_product(
        &current_actor(&state),
        &mut store,
        input,
    )?)
}

#[tauri::command]
fn add_stock(state: State<'_, Arc<AppState>>, input: StockInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::add_stock(
        &current_actor(&state),
        &mut store,
        &input.product_id,
        input.delta_milli,
        &input.reason,
        &input.note,
    )?)
}

#[tauri::command]
fn receive_stock(
    state: State<'_, Arc<AppState>>,
    input: ReceiveStockInput,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::receive_stock(
        &current_actor(&state),
        &mut store,
        input,
    )?)
}

#[tauri::command]
fn loss_stock(state: State<'_, Arc<AppState>>, input: LossStockInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::loss_stock(&current_actor(&state), &mut store, input)?)
}

#[tauri::command]
fn adjust_stock(state: State<'_, Arc<AppState>>, input: AdjustStockInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::adjust_stock(
        &current_actor(&state),
        &mut store,
        input,
    )?)
}

#[tauri::command]
fn change_price(
    state: State<'_, Arc<AppState>>,
    product_id: String,
    price_cents: i64,
    strategy: String,
    reason: String,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::change_price(
        &current_actor(&state),
        &mut store,
        &product_id,
        price_cents,
        &strategy,
        &reason,
    )?)
}

#[tauri::command]
fn cancel_pending_price(
    state: State<'_, Arc<AppState>>,
    product_id: String,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::cancel_pending_price(
        &current_actor(&state),
        &mut store,
        &product_id,
    )?)
}

#[tauri::command]
fn list_stock_moves(
    state: State<'_, Arc<AppState>>,
    product_id: Option<String>,
    limit: i64,
) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(pos_core::queries::list_stock_moves(
        &store.conn,
        product_id.as_deref(),
        limit
    )?))
}

#[tauri::command]
fn list_price_changes(
    state: State<'_, Arc<AppState>>,
    product_id: Option<String>,
    limit: i64,
) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(pos_core::queries::list_price_changes(
        &store.conn,
        product_id.as_deref(),
        limit
    )?))
}

#[tauri::command]
fn list_code_conflicts(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(pos_core::queries::list_code_conflicts(&store.conn)?))
}

#[tauri::command]
fn resolve_code_conflict(
    state: State<'_, Arc<AppState>>,
    barcode: String,
    chosen_product_id: String,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::resolve_code_conflict(
        &current_actor(&state),
        &mut store,
        &barcode,
        &chosen_product_id,
    )?)
}

#[tauri::command]
fn list_units(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(pos_core::queries::list_units(&store.conn)?))
}

#[tauri::command]
fn create_sale(state: State<'_, Arc<AppState>>, input: SaleInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::create_sale(&current_actor(&state), &mut store, input)?)
}

#[tauri::command]
fn cancel_sale(
    state: State<'_, Arc<AppState>>,
    id: String,
    reason: String,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::cancel_sale(
        &current_actor(&state),
        &mut store,
        &id,
        &reason,
    )?)
}

#[tauri::command]
fn quote_cart(
    state: State<'_, Arc<AppState>>,
    input: ops::QuoteCartInput,
) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(ops::quote_cart(&store.conn, &input)?))
}

#[tauri::command]
fn save_pending_cart(
    state: State<'_, Arc<AppState>>,
    slot: i64,
    name: String,
    cart_json: String,
) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    ops::save_pending_cart(&store.conn, slot, &name, &cart_json)?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
fn get_pending_cart(state: State<'_, Arc<AppState>>, slot: i64) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(ops::get_pending_cart(&store.conn, slot)?))
}

#[tauri::command]
fn list_sales(
    state: State<'_, Arc<AppState>>,
    from: i64,
    to: i64,
    limit: Option<i64>,
    cursor: Option<String>,
) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    let lim = limit.unwrap_or(50).clamp(1, 500);
    let (c_time, c_id) = match cursor.as_deref() {
        Some(c) => match c.split_once('\t') {
            Some((time_str, id)) => (time_str.parse::<i64>().ok(), Some(id)),
            None => (None, None),
        },
        None => (None, None),
    };
    Ok(json!(queries::list_sales_cursor(
        &store.conn,
        from,
        to,
        lim,
        c_time,
        c_id,
    )?))
}

#[tauri::command]
fn get_sale(state: State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(queries::get_sale(&store.conn, &id)?))
}

#[tauri::command]
fn get_sale_for_return(state: State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(queries::sale_for_return(&store.conn, &id)?)
}

#[tauri::command]
fn register_refund(
    state: State<'_, Arc<AppState>>,
    input: ops::RegisterRefundInput,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::register_refund(
        &current_actor(&state),
        &mut store,
        input,
    )?)
}

#[tauri::command]
fn list_refunds(state: State<'_, Arc<AppState>>, limit: i64) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(queries::list_refunds(&store.conn, limit)?))
}

#[tauri::command]
fn list_orders(
    state: State<'_, Arc<AppState>>,
    status: Option<String>,
    kind: Option<String>,
) -> Result<Vec<dto::OrderDetail>, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(pos_core::queries::list_orders(
        &store.conn,
        status.as_deref(),
        kind.as_deref(),
        500,
    )?)
}

#[tauri::command]
fn get_order(
    state: State<'_, Arc<AppState>>,
    order_id: String,
) -> Result<Option<dto::OrderDetail>, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(pos_core::queries::get_order(&store.conn, &order_id)?)
}

#[tauri::command]
fn list_orders_due_today(
    state: State<'_, Arc<AppState>>,
    start_ms: i64,
    end_ms: i64,
) -> Result<Vec<dto::OrderDetail>, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(pos_core::queries::list_orders_due_today(
        &store.conn,
        start_ms,
        end_ms,
    )?)
}

#[tauri::command]
fn create_order(
    state: State<'_, Arc<AppState>>,
    input: dto::CreateOrderInput,
) -> Result<dto::OrderDetail, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    let order = ops::orders::create_order(&current_actor(&state), &mut store, input)?;
    notify_data_changed(&state);
    Ok(order)
}

#[tauri::command]
fn add_order_deposit(
    state: State<'_, Arc<AppState>>,
    input: dto::AddDepositInput,
) -> Result<(), String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    ops::orders::add_deposit(&current_actor(&state), &mut store, input)?;
    notify_data_changed(&state);
    Ok(())
}

#[tauri::command]
fn mark_order_ready(
    state: State<'_, Arc<AppState>>,
    order_id: String,
    note: Option<String>,
) -> Result<(), String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    ops::orders::mark_ready(&current_actor(&state), &mut store, &order_id, note)?;
    notify_data_changed(&state);
    Ok(())
}

#[tauri::command]
fn deliver_order(
    state: State<'_, Arc<AppState>>,
    input: dto::DeliverOrderInput,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    let res = ops::orders::deliver_order(&current_actor(&state), &mut store, input)?;
    notify_data_changed(&state);
    Ok(res)
}

#[tauri::command]
fn cancel_order(
    state: State<'_, Arc<AppState>>,
    input: dto::CancelOrderInput,
) -> Result<(), String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    ops::orders::cancel_order(&current_actor(&state), &mut store, input)?;
    notify_data_changed(&state);
    Ok(())
}

#[tauri::command]
fn list_promotions(state: State<'_, Arc<AppState>>) -> Result<Vec<dto::PromotionItem>, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(pos_core::queries::list_promotions(&store.conn)?)
}

#[tauri::command]
fn create_promotion(
    state: State<'_, Arc<AppState>>,
    input: dto::CreatePromotionInput,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    let res = ops::promotions::create_promotion(&current_actor(&state), &mut store, input)?;
    notify_data_changed(&state);
    Ok(res)
}

#[tauri::command]
fn end_promotion(
    state: State<'_, Arc<AppState>>,
    input: dto::EndPromotionInput,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    let res = ops::promotions::end_promotion(&current_actor(&state), &mut store, input)?;
    notify_data_changed(&state);
    Ok(res)
}

#[tauri::command]
fn set_customer_special_price(
    state: State<'_, Arc<AppState>>,
    input: dto::SetCustomerPriceInput,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    let res = ops::promotions::set_customer_price(&current_actor(&state), &mut store, input)?;
    notify_data_changed(&state);
    Ok(res)
}

#[tauri::command]
fn list_customers(state: State<'_, Arc<AppState>>, query: String) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(queries::list_customers(&store.conn, &query)?))
}

#[tauri::command]
fn save_customer(state: State<'_, Arc<AppState>>, input: CustomerInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::upsert_customer(
        &current_actor(&state),
        &mut store,
        input,
    )?)
}

#[tauri::command]
fn add_payment(state: State<'_, Arc<AppState>>, input: PaymentInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::add_payment(
        &current_actor(&state),
        &mut store,
        &input.customer_id,
        input.amount_cents,
        &input.method,
        &input.note,
    )?)
}

#[tauri::command]
fn cash_status(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(queries::cash_status(&store.conn, &store.device_id)?)
}

#[tauri::command]
fn list_cash_closes(state: State<'_, Arc<AppState>>, limit: Option<i64>) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(pos_core::queries::list_cash_closes(
        &store.conn,
        limit.unwrap_or(20)
    )?))
}

#[tauri::command]
fn combined_cash_status(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(pos_core::queries::combined_cash_status(&store.conn)?)
}

#[tauri::command]
fn open_cash(state: State<'_, Arc<AppState>>, input: CashOpenInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::open_cash(
        &current_actor(&state),
        &mut store,
        input.opening_cents,
        &input.note,
    )?)
}

#[tauri::command]
fn close_cash(state: State<'_, Arc<AppState>>, input: CashCloseInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::close_cash(
        &current_actor(&state),
        &mut store,
        input.counted_cents.map(pos_core::Cents),
        &input.note,
    )?)
}

#[tauri::command]
fn add_cash_move(state: State<'_, Arc<AppState>>, input: CashMoveInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::add_cash_move(
        &current_actor(&state),
        &mut store,
        &input.kind,
        input.amount_cents,
        &input.reason,
    )?)
}

#[tauri::command]
fn add_expense(state: State<'_, Arc<AppState>>, input: ExpenseInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::add_expense(
        &current_actor(&state),
        &mut store,
        &input.category,
        input.amount_cents,
        &input.note,
    )?)
}

#[tauri::command]
fn report(state: State<'_, Arc<AppState>>, from: i64, to: i64) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(queries::report(&store.conn, from, to)?)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LoanInput {
    customer_id: String,
    amount_cents: i64,
    due_at: Option<i64>,
    note: String,
    from_cash: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LoanPaymentInput {
    loan_id: String,
    amount_cents: i64,
    method: String,
    note: String,
    to_cash: bool,
}

#[tauri::command]
fn list_loans(
    state: State<'_, Arc<AppState>>,
    customer_id: Option<String>,
) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(queries::list_loans(
        &store.conn,
        customer_id.as_deref(),
        now_ms()
    )?))
}

#[tauri::command]
fn loan_detail(state: State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(queries::loan_detail(&store.conn, &id, now_ms())?))
}

#[tauri::command]
fn loan_totals(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(queries::loan_totals(&store.conn, now_ms())?)
}

#[tauri::command]
fn grant_loan(state: State<'_, Arc<AppState>>, input: LoanInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::grant_loan(
        &current_actor(&state),
        &mut store,
        &input.customer_id,
        input.amount_cents,
        input.due_at,
        &input.note,
        input.from_cash,
    )?)
}

#[tauri::command]
fn add_loan_payment(
    state: State<'_, Arc<AppState>>,
    input: LoanPaymentInput,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::add_loan_payment(
        &current_actor(&state),
        &mut store,
        &input.loan_id,
        input.amount_cents,
        &input.method,
        &input.note,
        input.to_cash,
    )?)
}

#[tauri::command]
fn sync_status(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    let conflicts: i64 = store
        .conn
        .query_row("SELECT COUNT(*) FROM event_conflicts", [], |r| r.get(0))
        .unwrap_or(0);
    Ok(json!({
        "device": {
            "id": store.device_id,
            "name": store.device_name,
            "short_code": store.short_code,
            "events": store.event_count().map_err(|e| e.to_string())?,
            "data_dir": state.data_dir.to_string_lossy(),
        },
        "port": state.port,
        "ip": local_ip_address::local_ip().map(|ip| ip.to_string()).unwrap_or_default(),
        "token": store.sync_token,
        "peers": peers_json(&store.conn).map_err(|e| e.to_string())?,
        "heads": store.heads().map_err(|e| e.to_string())?,
        "conflicts": conflicts,
    }))
}

#[derive(Debug, Deserialize)]
struct PairInput {
    code: String,
}

/// Contenido del QR. Lo genera `start_pairing` y lo lee `pair_with`.
#[derive(Debug, Deserialize)]
struct PairCode {
    v: u32,
    id: String,
    name: String,
    ip: String,
    port: u16,
    t: String,
}

/// Abre una ventana de emparejamiento de 5 minutos y devuelve el QR.
#[tauri::command]
fn start_pairing(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let ip = local_ip_address::local_ip()
        .map_err(|_| "No se encontró la IP de este equipo en la WiFi.".to_string())?;
    pair_code_for(state.inner(), &ip.to_string())
}

/// Arma el QR para una IP concreta. Separado del comando para poder probarlo.
fn pair_code_for(state: &AppState, ip: &str) -> Result<Value, String> {
    let token = server::open_pairing(state);
    let (id, name) = {
        let store = state.store.lock().map_err(|e| e.to_string())?;
        (store.device_id.clone(), store.device_name.clone())
    };
    let code = json!({
        "v": 2,
        "id": id,
        "name": name,
        "ip": ip,
        "port": state.port,
        "t": URL_SAFE_NO_PAD.encode(token),
    });
    let text = security::encode_pair_payload(&code.to_string());
    let qr = qrcode::QrCode::new(text.as_bytes()).map_err(|e| e.to_string())?;
    let svg = qr
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(240, 240)
        .build();
    Ok(json!({
        "svg": svg,
        "code": text,
        "expires_in_ms": security::PAIR_TTL_MS,
    }))
}

/// Empareja con el equipo que mostró el QR. Se llama desde el escáner o al
/// pegar el código.
#[tauri::command]
async fn pair_with(state: State<'_, Arc<AppState>>, input: PairInput) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || pair_blocking(&state, &input.code))
        .await
        .map_err(|e| e.to_string())?
}

fn pair_blocking(state: &AppState, text: &str) -> Result<Value, String> {
    let body = security::decode_pair_payload(text)?;
    let code: PairCode =
        serde_json::from_str(&body).map_err(|_| "El código está dañado.".to_string())?;
    if code.v != 2 {
        return Err("Ese código es de otra versión de Zyra.".to_string());
    }
    let token: [u8; 32] = URL_SAFE_NO_PAD
        .decode(&code.t)
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or("El código está dañado.".to_string())?;

    let (our_id, our_name) = {
        let store = state.store.lock().map_err(|e| e.to_string())?;
        (store.device_id.clone(), store.device_name.clone())
    };
    let address = format!("{}:{}", code.ip, code.port);
    let base = format!("http://{address}");
    let proof = security::pair_request_proof(&token, &our_id, &code.id);

    let client = http_client()?;
    let response = client
        .post(format!("{base}/pair"))
        .json(&json!({
            "device_id": our_id,
            "name": our_name,
            "port": state.port,
            "proof": proof,
        }))
        .send()
        .map_err(|e| {
            format!("No se pudo conectar con {address}. ¿Están en la misma WiFi? ({e})")
        })?;
    if response.status() == reqwest::StatusCode::FORBIDDEN {
        return Err(
            "El código venció o ya se usó. Genera uno nuevo en el otro equipo.".to_string(),
        );
    }
    let response: Value = response
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .map_err(|e| e.to_string())?;

    let host_id = response
        .get("device_id")
        .and_then(Value::as_str)
        .ok_or("El equipo no respondió como Zyra.".to_string())?
        .to_string();
    if host_id != code.id {
        return Err("El equipo que respondió no es el del código.".to_string());
    }
    let ack = response
        .get("proof")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !security::verify_hex_proof(&security::pair_ack_proof(&token, &our_id, &host_id), ack) {
        return Err("La respuesta no se pudo verificar. Vuelve a generar el código.".to_string());
    }
    let name = response
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(&code.name)
        .to_string();

    let key = security::derive_session_key(&token, &our_id, &host_id);
    {
        let store = state.store.lock().map_err(|e| e.to_string())?;
        upsert_peer(
            &store.conn,
            &host_id,
            &name,
            &address,
            &security::encode_key(&key),
            now_ms(),
        )
        .map_err(|e| e.to_string())?;
    }
    // Sincroniza ya, sin esperar al siguiente cambio.
    let _ = state.trigger.send(SyncTrigger::Seen {
        device_id: host_id.clone(),
        address: address.clone(),
    });
    Ok(json!({"device_id": host_id, "name": name, "address": address}))
}

#[tauri::command]
fn remove_peer(state: State<'_, Arc<AppState>>, device_id: String) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    let removed = store
        .conn
        .execute("DELETE FROM peers WHERE device_id = ?1", [device_id])
        .map_err(|e| e.to_string())?;
    Ok(json!({"removed": removed}))
}

#[tauri::command]
fn revoke_device(
    state: State<'_, Arc<AppState>>,
    device_id: String,
    reason: String,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(ops::revoke_device(
        &current_actor(&state),
        &mut store,
        &device_id,
        &reason,
    )?))
}

#[tauri::command]
fn list_quarantine(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    let mut stmt = store
        .conn
        .prepare("SELECT quarantine_id, device_id, reason, quarantined_at, status, resolution_note FROM quarantine ORDER BY quarantined_at DESC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "quarantine_id": r.get::<_, String>(0)?,
                "device_id": r.get::<_, String>(1)?,
                "reason": r.get::<_, String>(2)?,
                "quarantined_at": r.get::<_, i64>(3)?,
                "status": r.get::<_, String>(4)?,
                "resolution_note": r.get::<_, Option<String>>(5)?,
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(json!(out))
}

#[tauri::command]
fn resolve_quarantine(
    state: State<'_, Arc<AppState>>,
    quarantine_id: String,
    accept: bool,
    note: String,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(ops::resolve_quarantine(
        &current_actor(&state),
        &mut store,
        &quarantine_id,
        accept,
        &note,
    )?))
}

/// Las bases creadas antes del emparejamiento no tienen la columna de clave.
/// Un equipo sin clave no se sincroniza hasta emparejarse de nuevo.
fn add_secret_column(conn: &Connection) -> rusqlite::Result<()> {
    let columns: Vec<String> = conn
        .prepare("PRAGMA table_info(peers)")?
        .query_map([], |row| row.get::<_, String>(1))?
        .filter_map(Result::ok)
        .collect();
    if !columns.iter().any(|name| name == "secret") {
        conn.execute(
            "ALTER TABLE peers ADD COLUMN secret TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    if !columns.iter().any(|name| name == "acked_seq") {
        conn.execute(
            "ALTER TABLE peers ADD COLUMN acked_seq INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    Ok(())
}

pub fn upsert_peer(
    conn: &Connection,
    device_id: &str,
    name: &str,
    address: &str,
    secret: &str,
    now: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO peers (device_id, name, address, last_seen, last_result, secret)
         VALUES (?1, ?2, ?3, ?4, '', ?5)
         ON CONFLICT(device_id) DO UPDATE SET
            name = excluded.name, address = excluded.address,
            secret = excluded.secret, last_seen = excluded.last_seen",
        params![device_id, name, address, now, secret],
    )?;
    Ok(())
}

#[tauri::command]
async fn sync_now(state: State<'_, Arc<AppState>>, device_id: String) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || run_sync(&state, &device_id))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn trigger_sync_all(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    state
        .trigger
        .send(SyncTrigger::All)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn check_compatibility() -> compat::CompatReport {
    compat::generate_compat_report()
}

/// Motivos para revisar la sincronización. Se juntan y se procesan en lote.
pub enum SyncTrigger {
    /// Este equipo guardó un hecho nuevo.
    Local,
    /// Se abrió o volvió a primer plano la app: revisar a todos.
    All,
    /// Apareció en la red un equipo conocido, posiblemente con otra IP.
    Seen { device_id: String, address: String },
    /// Un equipo conocido dejó de anunciarse en la red.
    Gone { device_id: String },
}

fn paired_peer_ids(state: &AppState) -> Vec<String> {
    let Ok(store) = state.store.lock() else {
        return Vec::new();
    };
    let Ok(mut stmt) = store
        .conn
        .prepare("SELECT device_id FROM peers WHERE secret != ''")
    else {
        return Vec::new();
    };
    stmt.query_map([], |row| row.get::<_, String>(0))
        .map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default()
}

fn remember_address(state: &AppState, device_id: &str, address: &str) {
    if let Ok(store) = state.store.lock() {
        let _ = store.conn.execute(
            "UPDATE peers SET address = ?2, last_seen = ?3 WHERE device_id = ?1 AND secret != ''",
            params![device_id, address, now_ms()],
        );
    }
}

/// Un único hilo que sincroniza cuando hay cambios o aparece un equipo.
/// No hay latidos: si no pasa nada, no hay tráfico en la red.
fn sync_worker(rx: Receiver<SyncTrigger>, state: Arc<AppState>, app: tauri::AppHandle) {
    while let Ok(first) = rx.recv() {
        // Espera un poco para juntar cambios seguidos (por ejemplo, una venta
        // con varias líneas) y sincronizarlos en una sola ronda.
        std::thread::sleep(Duration::from_millis(400));
        let mut batch = vec![first];
        while let Ok(next) = rx.try_recv() {
            batch.push(next);
        }

        let mut everyone = false;
        let mut targets: Vec<String> = Vec::new();
        for trigger in batch {
            match trigger {
                SyncTrigger::Local | SyncTrigger::All => everyone = true,
                SyncTrigger::Seen { device_id, address } => {
                    state.online.lock().unwrap().insert(device_id.clone());
                    if !paired_peer_ids(&state).contains(&device_id) {
                        // Un equipo sin emparejar solo se anuncia; no se sincroniza.
                        link::set_link(&state, "new_device", "Hay un equipo nuevo en la red");
                        continue;
                    }
                    remember_address(&state, &device_id, &address);
                    if !targets.contains(&device_id) {
                        targets.push(device_id);
                    }
                }
                SyncTrigger::Gone { device_id } => {
                    state.online.lock().unwrap().remove(&device_id);
                    if paired_peer_ids(&state).contains(&device_id) {
                        let name = peer_name(&state, &device_id);
                        link::set_link(&state, "away", &format!("{name} está fuera de línea"));
                    }
                }
            }
        }
        if everyone {
            targets = paired_peer_ids(&state);
        }

        for device_id in targets {
            let payload = match run_sync(&state, &device_id) {
                Ok(result) => result,
                Err(error) => json!({"device_id": device_id, "error": error}),
            };
            let _ = app.emit("sync-finished", payload);
        }
    }
}

#[tauri::command]
fn export_backup(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let dir = state.data_dir.join("backups");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("pos-{}.db", pos_core::now_ms()));
    let store = state.store.lock().map_err(|e| e.to_string())?;
    store
        .conn
        .execute(
            "VACUUM INTO ?1",
            params![path.to_string_lossy().to_string()],
        )
        .map_err(|e| e.to_string())?;
    Ok(json!({"path": path.to_string_lossy()}))
}

#[tauri::command]
fn seed_demo_data(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    let count = seed::seed_demo(&mut store).map_err(|e| e.to_string())?;
    Ok(json!({"created": count}))
}

#[tauri::command]
fn rebuild_projections(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    store.rebuild().map_err(|e| e.to_string())?;
    Ok(json!({"hash": store.state_hash().map_err(|e| e.to_string())?}))
}

#[tauri::command]
fn debug_state(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!({
        "hash": store.state_hash().map_err(|e| e.to_string())?,
        "events": store.event_count().map_err(|e| e.to_string())?,
        "heads": store.heads().map_err(|e| e.to_string())?,
    }))
}

#[tauri::command]
fn current_link(state: State<'_, Arc<AppState>>) -> Result<link::LinkInfo, String> {
    Ok(link::current(&state))
}

#[tauri::command]
fn rename_device(state: State<'_, Arc<AppState>>, name: String) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    store
        .set_device_name(name.trim())
        .map_err(|e| e.to_string())?;
    let renamed = store.device_name.clone();
    drop(store);
    // El nombre viaja en cada sincronización: avisar para que llegue ya.
    let _ = state.trigger.send(SyncTrigger::Local);
    Ok(json!({"name": renamed}))
}

fn peers_json(conn: &Connection) -> rusqlite::Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT device_id, name, address, last_seen, last_result FROM peers
         ORDER BY last_seen DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(json!({
            "device_id": row.get::<_, String>(0)?,
            "name": row.get::<_, String>(1)?,
            "address": row.get::<_, String>(2)?,
            "last_seen": row.get::<_, Option<i64>>(3)?,
            "last_result": row.get::<_, String>(4)?,
        }))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Abre el diálogo de impresión nativo del sistema en escritorio.
///
/// `window.print()` dentro del WebView no siempre abre el diálogo en macOS;
/// esta ruta usa la impresión de WebKit a través de Tauri. En el teléfono no
/// existe impresión directa: el ticket se comparte o se manda a una app externa.
#[tauri::command]
fn print_ticket(window: tauri::WebviewWindow) -> Result<String, String> {
    #[cfg(desktop)]
    {
        window.print().map_err(|e| e.to_string())?;
        Ok("impreso".to_string())
    }
    #[cfg(mobile)]
    {
        let _ = window;
        Ok("no-disponible".to_string())
    }
}

#[tauri::command]
fn get_printer_settings(
    state: State<'_, Arc<AppState>>,
) -> Result<printer::PrinterSettings, AppError> {
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    Ok(printer::get_printer_settings_from_db(&store.conn))
}

#[tauri::command]
fn save_printer_settings(
    state: State<'_, Arc<AppState>>,
    settings: printer::PrinterSettings,
) -> Result<printer::PrinterResult, AppError> {
    let actor = current_actor(&state);
    let mut store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    printer::save_printer_settings_in_db(&actor, &mut store, &settings)
        .map_err(AppError::internal)?;
    Ok(printer::PrinterResult {
        success: true,
        message: "Configuración de impresora guardada.".to_string(),
    })
}

#[tauri::command]
fn test_printer(settings: printer::PrinterSettings) -> Result<printer::PrinterResult, AppError> {
    printer::test_printer_connection(&settings.ip, settings.port, settings.paper_width)
        .map_err(AppError::internal)
}

#[tauri::command]
fn print_sale_ticket(
    state: State<'_, Arc<AppState>>,
    sale_id: String,
) -> Result<printer::PrinterResult, AppError> {
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    printer::print_sale_ticket_job(&store.conn, &sale_id).map_err(AppError::internal)
}

#[tauri::command]
fn open_cash_drawer(state: State<'_, Arc<AppState>>) -> Result<printer::PrinterResult, AppError> {
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    printer::open_cash_drawer_job(&store.conn).map_err(AppError::internal)
}

#[tauri::command]
fn assign_internal_ean13(
    state: State<'_, Arc<AppState>>,
    product_id: String,
) -> Result<String, AppError> {
    let actor = current_actor(&state);
    let mut store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    labels::assign_product_internal_ean13(&actor, &mut store, &product_id)
        .map_err(AppError::internal)
}

#[tauri::command]
fn get_available_label_layouts() -> Result<Vec<pos_print::LabelLayout>, AppError> {
    Ok(labels::list_available_layouts())
}

#[tauri::command]
fn generate_labels_pdf(
    state: State<'_, Arc<AppState>>,
    input: labels::GenerateLabelsInput,
) -> Result<labels::GeneratedPdfResult, AppError> {
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    labels::generate_labels_pdf_job(&store.conn, &input).map_err(AppError::internal)
}

#[tauri::command]
fn generate_code_sheet_pdf(
    state: State<'_, Arc<AppState>>,
) -> Result<labels::GeneratedPdfResult, AppError> {
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    labels::generate_code_sheet_pdf_job(&store.conn).map_err(AppError::internal)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().plugin(tauri_plugin_opener::init());
    // Notificaciones del sistema solo en escritorio: iOS no las usa aquí.
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_notification::init());
    builder
        .setup(|app| {
            let data_dir = match std::env::var("POS_DATA_DIR") {
                Ok(value) => PathBuf::from(value),
                Err(_) => app
                    .path()
                    .app_data_dir()
                    .map_err(|e| format!("No hay carpeta de datos: {e}"))?,
            };
            std::fs::create_dir_all(&data_dir)?;
            let mut store = Store::open(data_dir.join("pos.db"), "Zyra")?;
            add_secret_column(&store.conn)?;
            // En el teléfono no se siembra catálogo: se recibe del equipo
            // principal en la primera sincronización. Sembrar en ambos crearía
            // productos duplicados con el mismo código de barras.
            #[cfg(desktop)]
            {
                let _ = seed::seed_demo(&mut store);
            }

            let port = std::env::var("POS_PORT")
                .ok()
                .and_then(|value| value.parse::<u16>().ok())
                .unwrap_or(47821);
            // Cada cambio local avisa al hilo de sincronización.
            let (sync_tx, sync_rx) = mpsc::channel::<SyncTrigger>();
            let local_tx = sync_tx.clone();
            store.set_on_change(move || {
                let _ = local_tx.send(SyncTrigger::Local);
            });

            let (device_id, short_code) = (store.device_id.clone(), store.short_code.clone());
            let state = Arc::new(AppState {
                store: Mutex::new(store),
                data_dir,
                port,
                pairing: Mutex::new(None),
                replay: Mutex::new(ReplayGuard::default()),
                trigger: sync_tx.clone(),
                app: OnceLock::new(),
                link: Mutex::new(link::LinkInfo {
                    state: "offline",
                    detail: String::new(),
                }),
                online: Mutex::new(Default::default()),
                sync_failures: Mutex::new(Default::default()),
                current_actor: Mutex::new(None),
            });
            let _ = state.app.set(app.handle().clone());
            app.manage(state.clone());
            let (idle, detail) = idle_link(&state);
            link::set_link(&state, idle, &detail);
            tauri::async_runtime::spawn(server::serve(state.clone(), port));

            let found_tx = sync_tx.clone();
            let gone_tx = sync_tx.clone();
            let announcement = match discovery::start(
                &device_id,
                &short_code,
                port,
                move |device_id, address| {
                    let _ = found_tx.send(SyncTrigger::Seen { device_id, address });
                },
                move |device_id| {
                    let _ = gone_tx.send(SyncTrigger::Gone { device_id });
                },
            ) {
                Ok(discovery) => Some(discovery),
                Err(error) => {
                    eprintln!("Zyra: sin descubrimiento automático: {error}");
                    None
                }
            };
            app.manage(Announcement(announcement));

            let worker_state = state.clone();
            let worker_app = app.handle().clone();
            std::thread::spawn(move || sync_worker(sync_rx, worker_state, worker_app));
            // Al abrir la app, se revisa a los equipos conocidos una vez.
            let _ = sync_tx.send(SyncTrigger::All);
            Ok(())
        })
        .on_window_event(|window, event| {
            let Some(state) = window.try_state::<Arc<AppState>>() else {
                return;
            };
            match event {
                // Al volver a la app se revisa a los equipos: el sistema pudo
                // pausar la red mientras estaba en segundo plano.
                tauri::WindowEvent::Focused(true) => {
                    refresh_idle_link(&state);
                    let _ = state.trigger.send(SyncTrigger::All);
                }
                // En iPhone, perder el foco significa pasar a segundo plano:
                // se avisa de salida antes de que el sistema congele la app.
                #[cfg(mobile)]
                tauri::WindowEvent::Focused(false) => {
                    let _ = say_goodbye(&state);
                }
                // Al cerrar la Mac se avisa y se espera un instante a que salga.
                #[cfg(desktop)]
                tauri::WindowEvent::CloseRequested { .. } => {
                    if let Ok(done) = say_goodbye(&state) {
                        let _ = done.recv_timeout(Duration::from_millis(1200));
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            needs_initial_setup,
            initial_setup,
            list_login_users,
            login,
            logout,
            current_session,
            reauth_step_up,
            list_products,
            find_product,
            matches_by_code,
            list_code_conflicts,
            resolve_code_conflict,
            list_units,
            save_product,
            add_stock,
            receive_stock,
            loss_stock,
            adjust_stock,
            change_price,
            cancel_pending_price,
            list_stock_moves,
            list_price_changes,
            create_sale,
            cancel_sale,
            quote_cart,
            save_pending_cart,
            get_pending_cart,
            list_sales,
            get_sale,
            get_sale_for_return,
            register_refund,
            list_refunds,
            list_orders,
            get_order,
            list_orders_due_today,
            create_order,
            add_order_deposit,
            mark_order_ready,
            deliver_order,
            cancel_order,
            list_promotions,
            create_promotion,
            end_promotion,
            set_customer_special_price,
            list_customers,
            save_customer,
            add_payment,
            cash_status,
            list_cash_closes,
            combined_cash_status,
            open_cash,
            close_cash,
            add_cash_move,
            add_expense,
            report,
            list_loans,
            loan_detail,
            loan_totals,
            grant_loan,
            add_loan_payment,
            sync_status,
            start_pairing,
            pair_with,
            remove_peer,
            revoke_device,
            list_quarantine,
            resolve_quarantine,
            sync_now,
            trigger_sync_all,
            export_backup,
            seed_demo_data,
            rebuild_projections,
            debug_state,
            rename_device,
            current_link,
            check_compatibility,
            print_ticket,
            get_printer_settings,
            save_printer_settings,
            test_printer,
            print_sale_ticket,
            open_cash_drawer,
            assign_internal_ean13,
            get_available_label_layouts,
            generate_labels_pdf,
            generate_code_sheet_pdf,
        ])
        .run(tauri::generate_context!())
        .expect("error al arrancar Zyra");
}

#[cfg(test)]
mod e2e {
    //! Dos equipos reales (servidores HTTP en localhost): emparejamiento con
    //! QR, sincronización cifrada en ambos sentidos, código de un solo uso y
    //! revocación.

    use super::*;

    fn make_state(name: &str, port: u16, seed: bool) -> Arc<AppState> {
        let mut store = Store::open_memory(name).unwrap();
        if seed {
            seed::seed_demo(&mut store).unwrap();
        }
        add_secret_column(&store.conn).unwrap();
        let (tx, _rx) = mpsc::channel();
        let state = Arc::new(AppState {
            store: Mutex::new(store),
            data_dir: PathBuf::new(),
            port,
            pairing: Mutex::new(None),
            replay: Mutex::new(ReplayGuard::default()),
            trigger: tx,
            app: OnceLock::new(),
            link: Mutex::new(link::LinkInfo {
                state: "offline",
                detail: String::new(),
            }),
            online: Mutex::new(Default::default()),
            sync_failures: Mutex::new(Default::default()),
            current_actor: Mutex::new(None),
        });
        let served = state.clone();
        std::thread::spawn(move || {
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(server::serve(served, port));
        });
        state
    }

    fn wait_for(port: u16) {
        for _ in 0..100 {
            if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("el servidor de prueba no arrancó en {port}");
    }

    fn device_id(state: &AppState) -> String {
        state.store.lock().unwrap().device_id.clone()
    }

    fn secret_for(state: &AppState, other: &str) -> String {
        state
            .store
            .lock()
            .unwrap()
            .conn
            .query_row(
                "SELECT secret FROM peers WHERE device_id = ?1",
                [other],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn state_hash(state: &AppState) -> String {
        state.store.lock().unwrap().state_hash().unwrap()
    }

    #[test]
    fn pair_sync_both_ways_replay_and_revoke() {
        let mac = make_state("Mac", 48101, true);
        let phone = make_state("iPhone", 48102, false);
        wait_for(48101);
        wait_for(48102);
        let (mac_id, phone_id) = (device_id(&mac), device_id(&phone));

        // 1. Emparejar con el QR de la Mac.
        let code = pair_code_for(&mac, "127.0.0.1").unwrap();
        let text = code["code"].as_str().unwrap().to_string();
        let paired = pair_blocking(&phone, &text).unwrap();
        assert_eq!(paired["device_id"], mac_id.as_str());

        // Ambos lados deben tener la misma clave de sesión.
        let key_on_mac = secret_for(&mac, &phone_id);
        assert!(!key_on_mac.is_empty());
        assert_eq!(key_on_mac, secret_for(&phone, &mac_id));

        // 2. El teléfono trae todo el catálogo y el historial de la Mac.
        let pulled = sync_peer_blocking(&phone, &mac_id).unwrap();
        assert!(pulled["received"].as_u64().unwrap() > 0);
        assert_eq!(state_hash(&phone), state_hash(&mac));

        // 3. Un cambio en el teléfono llega a la Mac.
        let product_id: String = phone
            .store
            .lock()
            .unwrap()
            .conn
            .query_row("SELECT id FROM products LIMIT 1", [], |r| r.get(0))
            .unwrap();
        ops::add_stock(
            &current_actor(&phone),
            &mut phone.store.lock().unwrap(),
            &product_id,
            2000,
            "prueba",
            "desde el teléfono",
        )
        .unwrap();
        let pushed = sync_peer_blocking(&mac, &phone_id).unwrap();
        assert!(pushed["received"].as_u64().unwrap() > 0);
        assert_eq!(state_hash(&phone), state_hash(&mac));

        // 4. Sincronizar otra vez no mueve nada.
        let again = sync_peer_blocking(&phone, &mac_id).unwrap();
        assert_eq!(again["received"], 0);
        assert_eq!(again["sent"], 0);

        // 4b. Un renombrado en el teléfono llega a la Mac en la siguiente sincronización.
        phone
            .store
            .lock()
            .unwrap()
            .set_device_name("iPhone de Caja")
            .unwrap();
        sync_peer_blocking(&phone, &mac_id).unwrap();
        let seen_by_mac: String = mac
            .store
            .lock()
            .unwrap()
            .conn
            .query_row(
                "SELECT name FROM peers WHERE device_id = ?1",
                [&phone_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(seen_by_mac, "iPhone de Caja");

        // 5. El mismo QR no sirve dos veces.
        assert!(pair_blocking(&phone, &text).is_err());

        // 5b. Al irse, el teléfono avisa y la Mac lo marca fuera de línea al instante.
        mac.online.lock().unwrap().insert(phone_id.clone());
        let phone_key = security::decode_key(&secret_for(&phone, &mac_id)).unwrap();
        let client = http_client().unwrap();
        secure_call(
            &client,
            "http://127.0.0.1:48101",
            "/v2/bye",
            &phone_key,
            &phone_id,
            &json!({}),
        )
        .unwrap();
        assert!(!mac.online.lock().unwrap().contains(&phone_id));
        assert_eq!(link::current(&mac).state, "away");

        // 6. Quitar un equipo en la Mac lo deja fuera: ya no entra con la clave.
        mac.store
            .lock()
            .unwrap()
            .conn
            .execute("DELETE FROM peers WHERE device_id = ?1", [&phone_id])
            .unwrap();
        let blocked = sync_peer_blocking(&phone, &mac_id).unwrap_err();
        assert!(matches!(blocked, CallError::Revoked), "{blocked:?}");
    }

    #[test]
    fn code_from_another_pairing_is_rejected() {
        let mac = make_state("Mac2", 48103, false);
        let tablet = make_state("Tablet", 48104, false);
        wait_for(48103);
        wait_for(48104);
        let _first = pair_code_for(&mac, "127.0.0.1").unwrap();
        // Un QR viejo (token distinto al pendiente) no debe servir.
        let stale = security::encode_pair_payload(
            &json!({"v":2,"id":device_id(&mac),"name":"Mac2","ip":"127.0.0.1","port":48103,
                    "t":URL_SAFE_NO_PAD.encode(security::random_bytes::<32>())})
            .to_string(),
        );
        assert!(pair_blocking(&tablet, &stale).is_err());
    }

    // R76
    #[test]
    fn sincronizacion_completa_12000_eventos() {
        let mac = make_state("Mac12k", 48105, false);
        let phone = make_state("iPhone12k", 48106, false);
        wait_for(48105);
        wait_for(48106);
        let mac_id = device_id(&mac);

        let code = pair_code_for(&mac, "127.0.0.1").unwrap();
        pair_blocking(&phone, code["code"].as_str().unwrap()).unwrap();

        let events: Vec<_> = (0..12_000)
            .map(|i| pos_core::NewEvent::new("device.renamed", json!({"name": format!("Mac-{i}")})))
            .collect();
        mac.store.lock().unwrap().emit_batch(None, events).unwrap();
        assert_eq!(mac.store.lock().unwrap().event_count().unwrap(), 12000);

        let start = std::time::Instant::now();
        let result = sync_peer_blocking(&phone, &mac_id).unwrap();
        let duration = start.elapsed();
        println!("12 000 eventos sincronizados en {:?}", duration);

        assert_eq!(result["received"], 12000);
        assert_eq!(state_hash(&phone), state_hash(&mac));
    }

    // R76, R77
    #[test]
    fn prueba_de_corte_a_mitad_de_12000_eventos_y_reintento() {
        let mac = make_state("MacCut", 48107, false);
        let phone = make_state("PhoneCut", 48108, false);
        wait_for(48107);
        wait_for(48108);
        let (mac_id, phone_id) = (device_id(&mac), device_id(&phone));

        let code = pair_code_for(&mac, "127.0.0.1").unwrap();
        pair_blocking(&phone, code["code"].as_str().unwrap()).unwrap();

        let events: Vec<_> = (0..12_000)
            .map(|i| {
                pos_core::NewEvent::new("device.renamed", json!({"name": format!("Corte-{i}")}))
            })
            .collect();
        mac.store.lock().unwrap().emit_batch(None, events).unwrap();

        let client = http_client().unwrap();
        let key = security::decode_key(&secret_for(&phone, &mac_id)).unwrap();
        for _ in 0..6 {
            let local_seq = phone.store.lock().unwrap().max_seq_for(&mac_id).unwrap();
            let resp = secure_call(
                &client,
                "http://127.0.0.1:48107",
                "/v2/events/pull",
                &key,
                &phone_id,
                &json!({"device": mac_id, "after": local_seq, "limit": 1000}),
            )
            .unwrap();
            let batch: Vec<pos_core::Event> = serde_json::from_value(resp).unwrap();
            phone.store.lock().unwrap().import_applied(&batch).unwrap();
        }
        assert_eq!(
            phone.store.lock().unwrap().max_seq_for(&mac_id).unwrap(),
            6000
        );

        let result = sync_peer_blocking(&phone, &mac_id).unwrap();
        assert_eq!(result["received"], 6000);
        assert_eq!(phone.store.lock().unwrap().event_count().unwrap(), 12000);
        assert_eq!(state_hash(&phone), state_hash(&mac));
    }
}
