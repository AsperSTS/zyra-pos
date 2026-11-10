//! Sobre cifrado de cada petición y respuesta entre equipos, y la validación de quién llama.

use std::sync::Arc;

use axum::{
    body::{Body, Bytes},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use pos_core::now_ms;
use rusqlite::OptionalExtension;

use crate::security::{decode_key, open, request_aad, response_aad, seal};
use crate::state::{lock, AppState};

pub(super) struct OpenedRequest {
    device: String,
    key: [u8; 32],
    nonce: String,
    _ts: i64,
    plain: Vec<u8>,
}

/// Llave de sesión del equipo emparejado; 401 si está revocado (R62), no está emparejado o su llave no es válida.
fn peer_key(state: &AppState, device: &str) -> Result<[u8; 32], StatusCode> {
    let store = lock(&state.store);
    // Si la base falla no se puede saber si el equipo está revocado: se rechaza (falla cerrado).
    let is_revoked = store
        .conn
        .query_row(
            "SELECT 1 FROM device_revocations WHERE device_id = ?1",
            [device],
            |_| Ok(()),
        )
        .optional()
        .map_err(|_| StatusCode::UNAUTHORIZED)?
        .is_some();
    if is_revoked {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let secret: Option<String> = store
        .conn
        .query_row(
            "SELECT secret FROM peers WHERE device_id = ?1",
            [device],
            |row| row.get(0),
        )
        .ok();
    secret
        .and_then(|value| decode_key(&value))
        .ok_or(StatusCode::UNAUTHORIZED)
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

    let key = peer_key(state, &device)?;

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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::mpsc;

    use axum::http::HeaderValue;
    use pos_core::Store;

    use super::*;
    use crate::security::encode_key;

    const KEY: [u8; 32] = [9; 32];

    fn estado() -> AppState {
        let store = Store::open_memory("Caja").unwrap();
        let (tx, _rx) = mpsc::channel();
        let state = AppState::new(store, PathBuf::new(), 0, tx);
        crate::peers::upsert_peer(
            &lock(&state.store).conn,
            "CEL",
            "Celular",
            "1.1.1.1:1",
            &encode_key(&KEY),
            0,
        )
        .unwrap();
        state
    }

    /// Cabeceras y cuerpo de una petición bien armada de `device` con la llave `key`.
    fn peticion(key: &[u8; 32], device: &str, ts: i64) -> (HeaderMap, Vec<u8>) {
        let path = "/sync";
        let sellado = seal(key, |nonce| request_aad(path, device, ts, nonce), b"hola").unwrap();
        let mut headers = HeaderMap::new();
        headers.insert("x-zyra-device", HeaderValue::from_str(device).unwrap());
        headers.insert(
            "x-zyra-nonce",
            HeaderValue::from_str(&sellado.nonce_b64).unwrap(),
        );
        headers.insert(
            "x-zyra-ts",
            HeaderValue::from_str(&ts.to_string()).unwrap(),
        );
        (headers, sellado.ciphertext)
    }

    #[test]
    fn peticion_de_un_equipo_emparejado_se_abre() {
        let state = estado();
        let (headers, cuerpo) = peticion(&KEY, "CEL", now_ms());
        let abierta = open_request(&state, "/sync", &headers, &cuerpo).unwrap();
        assert_eq!(abierta.plain, b"hola");
        assert_eq!(abierta.device, "CEL");
    }

    #[test]
    fn faltan_cabeceras_equipo_desconocido_o_llave_equivocada_dan_401() {
        let state = estado();
        let (headers, cuerpo) = peticion(&KEY, "CEL", now_ms());

        let mut sin_nonce = headers.clone();
        sin_nonce.remove("x-zyra-nonce");
        assert_eq!(
            open_request(&state, "/sync", &sin_nonce, &cuerpo).err(),
            Some(StatusCode::UNAUTHORIZED)
        );

        let (h_ajeno, c_ajeno) = peticion(&KEY, "DESCONOCIDO", now_ms());
        assert_eq!(
            open_request(&state, "/sync", &h_ajeno, &c_ajeno).err(),
            Some(StatusCode::UNAUTHORIZED)
        );

        let (h_mala, c_mala) = peticion(&[1; 32], "CEL", now_ms());
        assert_eq!(
            open_request(&state, "/sync", &h_mala, &c_mala).err(),
            Some(StatusCode::UNAUTHORIZED)
        );
    }

    #[test]
    fn la_ruta_va_dentro_de_la_firma_y_no_se_puede_cambiar() {
        let state = estado();
        let (headers, cuerpo) = peticion(&KEY, "CEL", now_ms());
        assert_eq!(
            open_request(&state, "/otra-ruta", &headers, &cuerpo).err(),
            Some(StatusCode::UNAUTHORIZED)
        );
    }

    #[test]
    fn repetir_la_misma_peticion_se_rechaza() {
        let state = estado();
        let (headers, cuerpo) = peticion(&KEY, "CEL", now_ms());
        assert!(open_request(&state, "/sync", &headers, &cuerpo).is_ok());
        assert_eq!(
            open_request(&state, "/sync", &headers, &cuerpo).err(),
            Some(StatusCode::UNAUTHORIZED)
        );
    }

    #[test]
    fn un_equipo_revocado_no_entra_aunque_tenga_la_llave() {
        let state = estado();
        lock(&state.store)
            .conn
            .execute(
                "INSERT INTO device_revocations (device_id, revoked_by, reason, revoked_at) VALUES ('CEL', 'u', 'robado', 1)",
                [],
            )
            .unwrap();
        let (headers, cuerpo) = peticion(&KEY, "CEL", now_ms());
        assert_eq!(
            open_request(&state, "/sync", &headers, &cuerpo).err(),
            Some(StatusCode::UNAUTHORIZED)
        );
    }

    #[test]
    fn si_la_base_falla_no_se_puede_confirmar_la_revocacion_y_se_rechaza() {
        let state = estado();
        lock(&state.store)
            .conn
            .execute("DROP TABLE device_revocations", [])
            .unwrap();
        let (headers, cuerpo) = peticion(&KEY, "CEL", now_ms());
        assert_eq!(
            open_request(&state, "/sync", &headers, &cuerpo).err(),
            Some(StatusCode::UNAUTHORIZED)
        );
    }
}
