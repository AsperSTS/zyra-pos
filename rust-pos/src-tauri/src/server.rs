//! Servidor HTTP para la sincronización por LAN.
//!
//! No hay nube. Escucha en la red local y nada más. Cada dispositivo es a la
//! vez servidor y cliente: por eso la PC no es indispensable.
//!
//! Rutas:
//! - `GET  /hello`: identidad pública mínima (sin estado ni datos).
//! - `POST /pair`: emparejamiento con el token del QR. Válido una sola vez.
//! - `POST /v2/*`: todo lo demás va cifrado y autenticado (ver `security`).

use std::net::SocketAddr;
use std::sync::Arc;

use axum::{
    body::{Body, Bytes},
    extract::{ConnectInfo, DefaultBodyLimit, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use pos_core::{now_ms, Event};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::security::{
    decode_key, derive_session_key, encode_key, open, pair_ack_proof, pair_request_proof,
    request_aad, response_aad, seal, verify_hex_proof, PendingPairing, MAX_PAIR_ATTEMPTS,
};
use crate::state::{lock, AppState};

const PROTOCOL: u32 = 2;
const MAX_BODY: usize = 16 * 1024 * 1024;

#[derive(Debug, Deserialize)]
struct PairRequest {
    device_id: String,
    name: String,
    port: u16,
    proof: String,
}

#[derive(Debug, Deserialize)]
struct PullRequest {
    device: Option<String>,
    after: Option<i64>,
    limit: Option<i64>,
}

pub async fn serve(state: Arc<AppState>, port: u16) {
    let app = Router::new()
        .route("/hello", get(hello))
        .route("/pair", post(pair))
        .route("/v2/state", post(state_route))
        .route("/v2/events/pull", post(pull_events))
        .route("/v2/events/push", post(push_events))
        .route("/v2/bye", post(bye))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .with_state(state);

    match tokio::net::TcpListener::bind(("0.0.0.0", port)).await {
        Ok(listener) => {
            println!("Zyra: sincronización en el puerto {port}");
            let service = app.into_make_service_with_connect_info::<SocketAddr>();
            if let Err(error) = axum::serve(listener, service).await {
                eprintln!("Zyra: el servidor de sync se detuvo: {error}");
            }
        }
        Err(error) => {
            eprintln!("Zyra: no se pudo abrir el puerto {port}: {error}");
        }
    }
}

async fn hello(State(state): State<Arc<AppState>>) -> Json<Value> {
    tokio::task::spawn_blocking(move || {
        let store = lock(&state.store);
        json!({
            "protocol": PROTOCOL,
            "device_id": store.device_id,
            "name": store.device_name,
            "short_code": store.short_code,
        })
    })
    .await
    .map(Json)
    .unwrap_or_else(|_| Json(json!({"error": "internal"})))
}

/// Emparejamiento: el equipo que escaneó el QR demuestra que tiene el token.
/// El token nunca viaja; viaja una prueba HMAC que solo sirve para este par
/// de equipos y esta sesión de emparejamiento.
async fn pair(
    State(state): State<Arc<AppState>>,
    ConnectInfo(remote): ConnectInfo<SocketAddr>,
    Json(request): Json<PairRequest>,
) -> Result<Json<Value>, StatusCode> {
    tokio::task::spawn_blocking(move || pair_sync_blocking(&state, remote, request))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
}

fn pair_sync_blocking(
    state: &Arc<AppState>,
    remote: SocketAddr,
    request: PairRequest,
) -> Result<Json<Value>, StatusCode> {
    let now = now_ms();
    let (host_id, host_name) = {
        let store = lock(&state.store);
        (store.device_id.clone(), store.device_name.clone())
    };

    let token = {
        let mut guard = lock(&state.pairing);
        let Some(pending) = guard.as_mut() else {
            return Err(StatusCode::FORBIDDEN);
        };
        if now >= pending.expires_at {
            *guard = None;
            return Err(StatusCode::FORBIDDEN);
        }
        let expected = pair_request_proof(&pending.token, &request.device_id, &host_id);
        if !verify_hex_proof(&expected, &request.proof) {
            pending.failures += 1;
            if pending.failures >= MAX_PAIR_ATTEMPTS {
                *guard = None;
            }
            return Err(StatusCode::FORBIDDEN);
        }
        // Un solo uso: después de emparejar, el QR deja de servir.
        let token = pending.token;
        *guard = None;
        token
    };

    let key = derive_session_key(&token, &request.device_id, &host_id)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let address = format!("{}:{}", remote.ip(), request.port);
    {
        let store = lock(&state.store);
        crate::peers::upsert_peer(
            &store.conn,
            &request.device_id,
            &request.name,
            &address,
            &encode_key(&key),
            now,
        )
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    }
    let _ = state.trigger.send(crate::state::SyncTrigger::Seen {
        device_id: request.device_id.clone(),
        address: address.clone(),
    });
    crate::link::set_link(state, "searching", "Emparejado. Buscando el equipo");
    crate::link::notify(
        state,
        "sync",
        "ok",
        &format!("Emparejado con {}", request.name),
        "",
    );

    Ok(Json(json!({
        "device_id": host_id,
        "name": host_name,
        "proof": pair_ack_proof(&token, &request.device_id, &host_id),
    })))
}

struct OpenedRequest {
    device: String,
    key: [u8; 32],
    nonce: String,
    _ts: i64,
    plain: Vec<u8>,
}

/// Abre una petición cifrada: confirma el equipo, descifra y revisa la hora y
/// el nonce. Devuelve el texto claro y la clave para cifrar la respuesta.
fn open_request(
    state: &AppState,
    path: &str,
    headers: &HeaderMap,
    body: &[u8],
) -> Result<OpenedRequest, StatusCode> {
    let header_value = |name: &str| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string)
            .ok_or(StatusCode::UNAUTHORIZED)
    };
    let device = header_value("x-zyra-device")?;
    let nonce = header_value("x-zyra-nonce")?;
    let ts: i64 = header_value("x-zyra-ts")?
        .parse()
        .map_err(|_| StatusCode::UNAUTHORIZED)?;

    let key = {
        let store = lock(&state.store);
        // R62: Rechazar conexiones de un equipo revocado
        let is_revoked: bool = store
            .conn
            .query_row(
                "SELECT 1 FROM device_revocations WHERE device_id = ?1",
                [&device],
                |_| Ok(true),
            )
            .unwrap_or(false);
        if is_revoked {
            return Err(StatusCode::UNAUTHORIZED);
        }

        let secret: Option<String> = store
            .conn
            .query_row(
                "SELECT secret FROM peers WHERE device_id = ?1",
                [&device],
                |row| row.get(0),
            )
            .ok();
        secret
            .and_then(|value| decode_key(&value))
            .ok_or(StatusCode::UNAUTHORIZED)?
    };

    let plain = open(&key, &nonce, &request_aad(path, &device, ts, &nonce), body)
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    lock(&state.replay)
        .check(&device, &nonce, ts, now_ms())
        .map_err(|_| StatusCode::UNAUTHORIZED)?;

    Ok(OpenedRequest {
        device,
        key,
        nonce,
        _ts: ts,
        plain,
    })
}

/// Cifra la respuesta atada a la petición que contestó.
fn seal_response(key: &[u8; 32], path: &str, request_nonce: &str, plain: &[u8]) -> Response {
    let ts = now_ms();
    let Ok(sealed) = seal(
        key,
        |nonce| response_aad(path, request_nonce, ts, nonce),
        plain,
    ) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let (Ok(ts_value), Ok(nonce_value)) = (
        HeaderValue::from_str(&ts.to_string()),
        HeaderValue::from_str(&sealed.nonce_b64),
    ) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let mut headers = HeaderMap::new();
    headers.insert("x-zyra-ts", ts_value);
    headers.insert("x-zyra-nonce", nonce_value);
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    (StatusCode::OK, headers, Body::from(sealed.ciphertext)).into_response()
}

async fn authed<F>(
    state: Arc<AppState>,
    path: &'static str,
    headers: HeaderMap,
    body: Bytes,
    handle: F,
) -> Response
where
    F: FnOnce(&Arc<AppState>, &str, &[u8]) -> Result<Vec<u8>, String> + Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        let OpenedRequest {
            device,
            key,
            nonce,
            plain,
            ..
        } = match open_request(&state, path, &headers, &body) {
            Ok(opened) => opened,
            Err(status) => return status.into_response(),
        };
        match handle(&state, &device, &plain) {
            Ok(out) => seal_response(&key, path, &nonce, &out),
            Err(_) => StatusCode::BAD_REQUEST.into_response(),
        }
    })
    .await
    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn state_route(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    authed(state, "/v2/state", headers, body, |state, device, plain| {
        // El otro equipo manda su nombre actual: se guarda para mostrarlo.
        if let Ok(hello) = serde_json::from_slice::<Value>(plain) {
            if let Some(name) = hello.get("name").and_then(Value::as_str) {
                let store = lock(&state.store);
                let _ = crate::peers::rename_peer(&store.conn, device, name);
            }
        }
        let store = lock(&state.store);
        let out = json!({
            "device_id": store.device_id,
            "name": store.device_name,
            "heads": store.heads().map_err(|e| e.to_string())?,
            "state_hash": store.state_hash().map_err(|e| e.to_string())?,
        });
        serde_json::to_vec(&out).map_err(|e| e.to_string())
    })
    .await
}

async fn pull_events(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    authed(
        state,
        "/v2/events/pull",
        headers,
        body,
        |state, _device, plain| {
            let request: PullRequest = serde_json::from_slice(plain).map_err(|e| e.to_string())?;
            let limit = request.limit.unwrap_or(1000).clamp(1, 5000);
            let store = lock(&state.store);
            let events = store
                .export_since(request.device.as_deref(), request.after.unwrap_or(0), limit)
                .map_err(|e| e.to_string())?;
            serde_json::to_vec(&events).map_err(|e| e.to_string())
        },
    )
    .await
}

async fn push_events(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    authed(
        state,
        "/v2/events/push",
        headers,
        body,
        |state, device, plain| {
            let events: Vec<Event> = serde_json::from_slice(plain).map_err(|e| e.to_string())?;
            // T1.11 paso 4: rechazar eventos cuyo device_id no sea el del equipo autenticado
            for ev in &events {
                if ev.device_id != device {
                    return Err(format!(
                        "evento rechazado: device_id '{}' no coincide con el autenticado '{}'",
                        ev.device_id, device
                    ));
                }
            }
            let mut store = lock(&state.store);
            let applied = store.import_applied(&events).map_err(|e| e.to_string())?;
            let (own_id, own_name) = (store.device_id.clone(), store.device_name.clone());
            // Avisa a este equipo de lo que hizo el otro: así cada caja ve las
            // ventas y cambios de las demás en cuanto llegan.
            crate::link::announce_applied(state, &store.conn, &own_id, &own_name, &applied);
            drop(store);
            eprintln!(
                "Zyra recibido: {} de {} eventos nuevos",
                applied.len(),
                events.len()
            );
            if !applied.is_empty() {
                // Llegaron cambios de otro equipo: la pantalla tiene que recargarse.
                crate::state::notify_data_changed(state);
            }
            serde_json::to_vec(&json!({ "accepted": applied.len() })).map_err(|e| e.to_string())
        },
    )
    .await
}

/// Aviso de salida: el otro equipo pasó a segundo plano o se cerró. Se marca
/// fuera de línea al instante, sin esperar a un intento de sincronización.
async fn bye(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    authed(state, "/v2/bye", headers, body, |state, device, _plain| {
        lock(&state.online).remove(device);
        let name = crate::link::peer_name_of(state, device);
        crate::link::set_link(state, "away", &format!("{name} está fuera de línea"));
        serde_json::to_vec(&json!({ "ok": true })).map_err(|e| e.to_string())
    })
    .await
}

/// Abre una ventana de emparejamiento con un token nuevo de un solo uso.
pub fn open_pairing(state: &AppState) -> [u8; 32] {
    let pending = PendingPairing::new(now_ms());
    let token = pending.token;
    *lock(&state.pairing) = Some(pending);
    token
}
