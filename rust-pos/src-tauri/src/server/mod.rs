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
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::HeaderMap,
    response::Response,
    routing::{get, post},
    Json, Router,
};
use pos_core::Event;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::state::{lock, AppState};

const PROTOCOL: u32 = 2;
const MAX_BODY: usize = 16 * 1024 * 1024;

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

mod pair;
mod sealed;

pub use pair::open_pairing;
use pair::pair;
use sealed::authed;
