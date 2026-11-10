//! Emparejamiento de equipos: prueba HMAC del token de un solo uso.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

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

/// Valida la prueba del equipo que quiere emparejar contra la ventana abierta y la consume.
/// Sin ventana, vencida o con prueba mala responde 403; tras `MAX_PAIR_ATTEMPTS` fallos la ventana
/// se cierra. Con prueba buena devuelve el token y la ventana queda cerrada (un solo uso).
fn consume_pairing(
    pairing: &Mutex<Option<PendingPairing>>,
    now: i64,
    request: &PairRequest,
    host_id: &str,
) -> Result<[u8; 32], StatusCode> {
    let mut guard = lock(pairing);
    let Some(pending) = guard.as_mut() else {
        return Err(StatusCode::FORBIDDEN);
    };
    if now >= pending.expires_at {
        *guard = None;
        return Err(StatusCode::FORBIDDEN);
    }
    let expected = pair_request_proof(&pending.token, &request.device_id, host_id);
    if !verify_hex_proof(&expected, &request.proof) {
        pending.failures += 1;
        if pending.failures >= MAX_PAIR_ATTEMPTS {
            *guard = None;
        }
        return Err(StatusCode::FORBIDDEN);
    }
    let token = pending.token;
    *guard = None;
    Ok(token)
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

    let token = consume_pairing(&state.pairing, now, &request, &host_id)?;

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

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = "HOST";

    fn solicitud(token: &[u8; 32], prueba_buena: bool) -> PairRequest {
        let proof = if prueba_buena {
            pair_request_proof(token, "CLIENTE", HOST)
        } else {
            "00".repeat(32)
        };
        PairRequest {
            device_id: "CLIENTE".into(),
            name: "Cel".into(),
            port: 7777,
            proof,
        }
    }

    fn ventana(now: i64) -> (Mutex<Option<PendingPairing>>, [u8; 32]) {
        let pendiente = PendingPairing::new(now);
        let token = pendiente.token;
        (Mutex::new(Some(pendiente)), token)
    }

    #[test]
    fn sin_ventana_abierta_se_rechaza() {
        let cerrada = Mutex::new(None);
        let r = consume_pairing(&cerrada, 0, &solicitud(&[1; 32], true), HOST);
        assert_eq!(r, Err(StatusCode::FORBIDDEN));
    }

    #[test]
    fn prueba_buena_devuelve_el_token_y_cierra_la_ventana() {
        let (pairing, token) = ventana(1_000);
        let r = consume_pairing(&pairing, 2_000, &solicitud(&token, true), HOST);
        assert_eq!(r, Ok(token));
        assert!(lock(&pairing).is_none(), "un solo uso");
        let otra = consume_pairing(&pairing, 2_001, &solicitud(&token, true), HOST);
        assert_eq!(otra, Err(StatusCode::FORBIDDEN));
    }

    #[test]
    fn ventana_vencida_se_rechaza_y_se_cierra() {
        let (pairing, token) = ventana(1_000);
        let vencida = 1_000 + crate::security::PAIR_TTL_MS;
        let r = consume_pairing(&pairing, vencida, &solicitud(&token, true), HOST);
        assert_eq!(r, Err(StatusCode::FORBIDDEN));
        assert!(lock(&pairing).is_none());
    }

    #[test]
    fn cinco_pruebas_malas_cierran_la_ventana_aunque_luego_llegue_la_buena() {
        let (pairing, token) = ventana(1_000);
        for i in 1..=MAX_PAIR_ATTEMPTS {
            let r = consume_pairing(&pairing, 2_000, &solicitud(&token, false), HOST);
            assert_eq!(r, Err(StatusCode::FORBIDDEN));
            let abierta = lock(&pairing).is_some();
            assert_eq!(abierta, i < MAX_PAIR_ATTEMPTS, "intento {i}");
        }
        let buena = consume_pairing(&pairing, 2_001, &solicitud(&token, true), HOST);
        assert_eq!(buena, Err(StatusCode::FORBIDDEN));
    }

    #[test]
    fn una_prueba_mala_no_gasta_la_ventana_para_la_buena_siguiente() {
        let (pairing, token) = ventana(1_000);
        assert_eq!(
            consume_pairing(&pairing, 2_000, &solicitud(&token, false), HOST),
            Err(StatusCode::FORBIDDEN)
        );
        assert_eq!(
            consume_pairing(&pairing, 2_001, &solicitud(&token, true), HOST),
            Ok(token)
        );
    }
}
