//! Emparejamiento de equipos: prueba HMAC del token de un solo uso.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::{
    extract::{ConnectInfo, State},
    http::StatusCode,
    Json,
};
use pos_core::now_ms;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::security::{
    derive_session_key, encode_key, pair_ack_proof, pair_request_proof, verify_hex_proof,
    PendingPairing, MAX_PAIR_ATTEMPTS,
};
use crate::state::{lock, AppState};

#[derive(Debug, Deserialize)]
pub(super) struct PairRequest {
    device_id: String,
    name: String,
    port: u16,
    proof: String,
}

/// Emparejamiento: el equipo que escaneó el QR demuestra que tiene el token.
/// El token nunca viaja; viaja una prueba HMAC que solo sirve para este par
/// de equipos y esta sesión de emparejamiento.
pub(super) async fn pair(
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

/// Abre una ventana de emparejamiento con un token nuevo de un solo uso.
pub fn open_pairing(state: &AppState) -> [u8; 32] {
    let pending = PendingPairing::new(now_ms());
    let token = pending.token;
    *lock(&state.pairing) = Some(pending);
    token
}
