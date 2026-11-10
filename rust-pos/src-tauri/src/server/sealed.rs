//! Sobre cifrado de cada petición y respuesta entre equipos, y la validación de quién llama.

use std::sync::Arc;

use axum::{
    body::{Body, Bytes},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use pos_core::now_ms;

use crate::security::{decode_key, open, request_aad, response_aad, seal};
use crate::state::{lock, AppState};

pub(super) struct OpenedRequest {
    device: String,
    key: [u8; 32],
    nonce: String,
    _ts: i64,
    plain: Vec<u8>,
}

/// Abre una petición cifrada: confirma el equipo, descifra y revisa la hora y
/// el nonce. Devuelve el texto claro y la clave para cifrar la respuesta.
pub(super) fn open_request(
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
pub(super) fn seal_response(
    key: &[u8; 32],
    path: &str,
    request_nonce: &str,
    plain: &[u8],
) -> Response {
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

pub(super) async fn authed<F>(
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
