//! Shell de Tauri: expone el núcleo a la UI y arranca el servidor de la LAN.

mod discovery;
mod link;
mod security;
mod server;

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use pos_core::now_ms;
use pos_core::ops::{self, CustomerInput, ProductInput, SaleInput};
use pos_core::{dto, seed, Actor, Event, Store};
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
    let mut value = dto::bootstrap(&store.conn, &store.device_id)?;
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
    query: String,
    all: bool,
) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(dto::list_products(&store.conn, &query, all, 500)?))
}

#[tauri::command]
fn find_product(state: State<'_, Arc<AppState>>, code: String) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(dto::find_product(&store.conn, &code)?))
}

fn current_actor() -> Actor {
    Actor::system()
}

#[tauri::command]
fn save_product(state: State<'_, Arc<AppState>>, input: ProductInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::upsert_product(&current_actor(), &mut store, input)?)
}

#[tauri::command]
fn add_stock(state: State<'_, Arc<AppState>>, input: StockInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::add_stock(
        &current_actor(),
        &mut store,
        &input.product_id,
        input.delta_milli,
        &input.reason,
        &input.note,
    )?)
}

#[tauri::command]
fn create_sale(state: State<'_, Arc<AppState>>, input: SaleInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::create_sale(&current_actor(), &mut store, input)?)
}

#[tauri::command]
fn cancel_sale(
    state: State<'_, Arc<AppState>>,
    id: String,
    reason: String,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::cancel_sale(
        &current_actor(),
        &mut store,
        &id,
        &reason,
    )?)
}

#[tauri::command]
fn list_sales(
    state: State<'_, Arc<AppState>>,
    from: i64,
    to: i64,
    limit: i64,
) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(dto::list_sales(&store.conn, from, to, limit)?))
}

#[tauri::command]
fn get_sale(state: State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(dto::get_sale(&store.conn, &id)?))
}

#[tauri::command]
fn list_customers(state: State<'_, Arc<AppState>>, query: String) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(dto::list_customers(&store.conn, &query)?))
}

#[tauri::command]
fn save_customer(state: State<'_, Arc<AppState>>, input: CustomerInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::upsert_customer(&current_actor(), &mut store, input)?)
}

#[tauri::command]
fn add_payment(state: State<'_, Arc<AppState>>, input: PaymentInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::add_payment(
        &current_actor(),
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
    Ok(dto::cash_status(&store.conn, &store.device_id)?)
}

#[tauri::command]
fn open_cash(state: State<'_, Arc<AppState>>, input: CashOpenInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::open_cash(
        &current_actor(),
        &mut store,
        input.opening_cents,
        &input.note,
    )?)
}

#[tauri::command]
fn close_cash(state: State<'_, Arc<AppState>>, input: CashCloseInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::close_cash(
        &current_actor(),
        &mut store,
        input.counted_cents.map(pos_core::Cents),
        &input.note,
    )?)
}

#[tauri::command]
fn add_cash_move(state: State<'_, Arc<AppState>>, input: CashMoveInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::add_cash_move(
        &current_actor(),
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
        &current_actor(),
        &mut store,
        &input.category,
        input.amount_cents,
        &input.note,
    )?)
}

#[tauri::command]
fn report(state: State<'_, Arc<AppState>>, from: i64, to: i64) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(dto::report(&store.conn, from, to)?)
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
    Ok(json!(dto::list_loans(
        &store.conn,
        customer_id.as_deref(),
        now_ms()
    )?))
}

#[tauri::command]
fn loan_detail(state: State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(dto::loan_detail(&store.conn, &id, now_ms())?))
}

#[tauri::command]
fn loan_totals(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(dto::loan_totals(&store.conn, now_ms())?)
}

#[tauri::command]
fn grant_loan(state: State<'_, Arc<AppState>>, input: LoanInput) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(ops::grant_loan(
        &current_actor(),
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
        &current_actor(),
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

/// Fallo de una llamada al otro equipo. Cada tipo tiene un aviso distinto.
#[derive(Debug)]
pub enum CallError {
    /// No hubo respuesta: apagado, fuera de la red o dormido.
    Unreachable(String),
    /// El otro equipo ya no tiene esta clave: hay que volver a emparejar.
    Revoked,
    /// Respondió, pero con un error o con datos que no se pueden usar.
    Failed(String),
}

impl From<String> for CallError {
    fn from(value: String) -> Self {
        CallError::Failed(value)
    }
}

/// Una llamada cifrada y autenticada al otro equipo.
fn secure_call(
    client: &reqwest::blocking::Client,
    base: &str,
    path: &str,
    key: &[u8; 32],
    our_id: &str,
    body: &Value,
) -> Result<Value, CallError> {
    let plain = serde_json::to_vec(body).map_err(|e| e.to_string())?;
    let ts = now_ms();
    let sealed = security::seal(
        key,
        |nonce| security::request_aad(path, our_id, ts, nonce),
        &plain,
    );
    let response = client
        .post(format!("{base}{path}"))
        .header("x-zyra-device", our_id)
        .header("x-zyra-ts", ts.to_string())
        .header("x-zyra-nonce", sealed.nonce_b64.as_str())
        .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
        .body(sealed.ciphertext)
        .send()
        .map_err(|e| CallError::Unreachable(format!("{base}: {e}")))?;

    if response.status() == reqwest::StatusCode::UNAUTHORIZED {
        return Err(CallError::Revoked);
    }
    if !response.status().is_success() {
        return Err(CallError::Failed(format!(
            "respondió {}",
            response.status()
        )));
    }
    let headers = response.headers().clone();
    let response_ts: i64 = headers
        .get("x-zyra-ts")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok())
        .ok_or("Respuesta sin firma.".to_string())?;
    let response_nonce = headers
        .get("x-zyra-nonce")
        .and_then(|value| value.to_str().ok())
        .ok_or("Respuesta sin firma.".to_string())?
        .to_string();
    let cipher = response.bytes().map_err(|e| e.to_string())?;
    let aad = security::response_aad(path, &sealed.nonce_b64, response_ts, &response_nonce);
    let plain = security::open(key, &response_nonce, &aad, &cipher)?;
    Ok(serde_json::from_slice(&plain).map_err(|e| e.to_string())?)
}

fn peer_name(state: &AppState, device_id: &str) -> String {
    let Ok(store) = state.store.lock() else {
        return "el otro equipo".to_string();
    };
    store
        .conn
        .query_row(
            "SELECT name FROM peers WHERE device_id = ?1",
            [device_id],
            |row| row.get::<_, String>(0),
        )
        .unwrap_or_else(|_| "el otro equipo".to_string())
}

/// Sincroniza con un equipo y actualiza el semáforo y los avisos según el resultado.
/// Devuelve un mensaje legible si falla.
fn run_sync(state: &AppState, device_id: &str) -> Result<Value, String> {
    let name = peer_name(state, device_id);
    link::set_link(state, "connecting", &format!("Conectando con {name}"));
    match sync_peer_blocking(state, device_id) {
        Ok(result) => {
            // Si la conexión funcionó, el equipo está en línea.
            state.online.lock().unwrap().insert(device_id.to_string());
            eprintln!(
                "Zyra sync {name}: recibidos {}, enviados {}",
                result["received"], result["sent"]
            );
            notify_data_changed(state);
            link::set_link(state, "connected", &format!("Conectado con {name}"));
            Ok(result)
        }
        Err(CallError::Unreachable(error)) => {
            eprintln!("Zyra sync {name}: sin respuesta ({error})");
            let pending = pending_changes(state, device_id);
            let pending_text = if pending > 0 {
                format!("{pending} cambios guardados esperando envío")
            } else {
                "Sin cambios pendientes".to_string()
            };
            if local_ip_address::local_ip().is_err() {
                // Sin WiFi no es un error: solo estamos fuera de línea.
                link::set_link(state, "offline", "Sin WiFi. Los cambios se guardan aquí");
            } else if state.online.lock().unwrap().contains(device_id) {
                // El equipo se anuncia en la red pero la conexión falla: eso sí es un error.
                link::set_link(
                    state,
                    "conn_error",
                    &format!("{name} está en la red pero no responde"),
                );
                link::notify(
                    state,
                    "error",
                    "error",
                    &format!("Error de conexión con {name}"),
                    &pending_text,
                );
            } else {
                // No aparece en la red: apagado o lejos. No es un error.
                link::set_link(state, "away", &format!("{name} está fuera de línea"));
            }
            Err(format!("No se pudo conectar con {name}."))
        }
        Err(CallError::Revoked) => {
            link::set_link(state, "revoked", &format!("Vuelve a emparejar con {name}"));
            link::notify(
                state,
                "error",
                "error",
                &format!("{name} ya no reconoce este equipo"),
                "Empareja de nuevo desde Ajustes",
            );
            Err(format!("{name} ya no reconoce este emparejamiento."))
        }
        Err(CallError::Failed(error)) => {
            eprintln!("Zyra sync {name}: {error}");
            link::set_link(
                state,
                "sync_error",
                &format!("Error al sincronizar con {name}"),
            );
            link::notify(
                state,
                "error",
                "error",
                &format!("Error de sincronización con {name}"),
                &error,
            );
            Err(format!("Error de sincronización con {name}: {error}"))
        }
    }
}

fn pending_changes(state: &AppState, device_id: &str) -> i64 {
    let Ok(store) = state.store.lock() else {
        return 0;
    };
    let our_id = store.device_id.clone();
    link::pending_for(&store.conn, device_id, &our_id)
}

fn sync_peer_blocking(state: &AppState, device_id: &str) -> Result<Value, CallError> {
    let (address, name, key, our_id, our_name) = {
        let store = state.store.lock().map_err(|e| e.to_string())?;
        let (address, name, secret): (String, String, String) = store
            .conn
            .query_row(
                "SELECT address, name, secret FROM peers WHERE device_id = ?1 AND secret != ''",
                [device_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .map_err(|_| "Ese equipo ya no está emparejado.".to_string())?;
        let key = security::decode_key(&secret)
            .ok_or("La clave del equipo está dañada. Empareja de nuevo.".to_string())?;
        (
            address,
            name,
            key,
            store.device_id.clone(),
            store.device_name.clone(),
        )
    };
    let base = format!("http://{address}");
    let client = http_client()?;

    // El nombre viaja en cada sincronización para que el otro equipo lo vea.
    let remote = secure_call(
        &client,
        &base,
        "/v2/state",
        &key,
        &our_id,
        &json!({"name": our_name}),
    )?;
    let peer_name = remote
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(&name)
        .to_string();
    if peer_name != name {
        let store = state.store.lock().map_err(|e| e.to_string())?;
        link::notify(
            state,
            "name",
            "info",
            &format!("{name} cambió su nombre a {peer_name}"),
            "",
        );
        let _ = store.conn.execute(
            "UPDATE peers SET name = ?2 WHERE device_id = ?1",
            params![device_id, peer_name],
        );
    }
    link::set_link(state, "syncing", &format!("Sincronizando con {peer_name}"));
    let heads = remote
        .get("heads")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut received = 0usize;
    for head in &heads {
        let device = match head.get("device_id").and_then(Value::as_str) {
            Some(value) if !value.is_empty() => value.to_string(),
            _ => continue,
        };
        let remote_seq = head.get("seq").and_then(Value::as_i64).unwrap_or(0);
        let local_seq = {
            let store = state.store.lock().map_err(|e| e.to_string())?;
            store.max_seq_for(&device).map_err(|e| e.to_string())?
        };
        if remote_seq > local_seq {
            let response = secure_call(
                &client,
                &base,
                "/v2/events/pull",
                &key,
                &our_id,
                &json!({"device": device, "after": local_seq, "limit": 5000}),
            )?;
            let events: Vec<Event> = serde_json::from_value(response).map_err(|e| e.to_string())?;
            let mut store = state.store.lock().map_err(|e| e.to_string())?;
            let applied = store.import_applied(&events).map_err(|e| e.to_string())?;
            link::announce_applied(state, &store.conn, &our_id, &our_name, &applied);
            received += applied.len();
        }
    }

    let peer_seq = heads
        .iter()
        .find(|h| h.get("device_id").and_then(Value::as_str) == Some(our_id.as_str()))
        .and_then(|h| h.get("seq").and_then(Value::as_i64))
        .unwrap_or(0);
    let (events, our_max) = {
        let store = state.store.lock().map_err(|e| e.to_string())?;
        let events = store
            .export_since(Some(&our_id), peer_seq, 5000)
            .map_err(|e| e.to_string())?;
        (
            events,
            store.max_seq_for(&our_id).map_err(|e| e.to_string())?,
        )
    };

    let mut sent = 0i64;
    if !events.is_empty() {
        let response = secure_call(
            &client,
            &base,
            "/v2/events/push",
            &key,
            &our_id,
            &serde_json::to_value(&events).map_err(|e| e.to_string())?,
        )?;
        sent = response
            .get("accepted")
            .and_then(Value::as_i64)
            .unwrap_or(0);
    }

    let summary = format!("recibidos {received}, enviados {sent}");
    {
        let store = state.store.lock().map_err(|e| e.to_string())?;
        store
            .conn
            .execute(
                "UPDATE peers SET name = ?2, last_seen = ?3, last_result = ?4 WHERE device_id = ?1",
                params![device_id, peer_name, now_ms(), summary],
            )
            .map_err(|e| e.to_string())?;
        // Todo lo propio hasta aquí ya lo tiene el otro equipo.
        link::mark_acked(&store.conn, device_id, our_max);
    }
    if received + sent as usize > 0 {
        link::notify(
            state,
            "sync",
            "ok",
            &format!("Sincronización completa con {peer_name}"),
            &format!("recibidos {received} · enviados {sent}"),
        );
    }

    Ok(json!({
        "device_id": device_id,
        "name": peer_name,
        "received": received,
        "sent": sent,
        "summary": summary,
    }))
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

/// Avisa a cada equipo emparejado que este se va. Una sola vez por transición,
/// sin latidos. El receptor avisa cuando terminan los envíos.
fn say_goodbye(state: &AppState) -> Result<Receiver<()>, String> {
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let (our_id, targets) = {
        let store = state.store.lock().map_err(|e| e.to_string())?;
        let mut stmt = store
            .conn
            .prepare("SELECT address, secret FROM peers WHERE secret != ''")
            .map_err(|e| e.to_string())?;
        let rows: Vec<(String, String)> = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();
        let targets: Vec<(String, [u8; 32])> = rows
            .into_iter()
            .filter_map(|(address, secret)| {
                security::decode_key(&secret).map(|key| (format!("http://{address}"), key))
            })
            .collect();
        (store.device_id.clone(), targets)
    };
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_millis(1500))
        .build()
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        for (base, key) in targets {
            let _ = secure_call(&client, &base, "/v2/bye", &key, &our_id, &json!({}));
        }
        let _ = done_tx.send(());
    });
    Ok(done_rx)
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

fn http_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| e.to_string())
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
            list_products,
            find_product,
            save_product,
            add_stock,
            create_sale,
            cancel_sale,
            list_sales,
            get_sale,
            list_customers,
            save_customer,
            add_payment,
            cash_status,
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
            sync_now,
            export_backup,
            seed_demo_data,
            rebuild_projections,
            debug_state,
            rename_device,
            current_link,
            print_ticket,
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
            &current_actor(),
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
}
