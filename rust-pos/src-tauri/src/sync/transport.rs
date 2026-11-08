//! Capa de transporte HTTP cifrado y autenticado para sincronización LAN.

use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use pos_core::now_ms;
use serde_json::{json, Value};

use crate::security;
use crate::state::AppState;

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

pub fn http_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| e.to_string())
}

/// Una llamada cifrada y autenticada al otro equipo.
pub fn secure_call(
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
    )?;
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
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| "Respuesta sin firma.".to_string())?;
    let response_nonce = headers
        .get("x-zyra-nonce")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| "Respuesta sin firma.".to_string())?
        .to_string();
    let cipher = response.bytes().map_err(|e| e.to_string())?;
    let aad = security::response_aad(path, &sealed.nonce_b64, response_ts, &response_nonce);
    let decrypted = security::open(key, &response_nonce, &aad, &cipher)?;
    Ok(serde_json::from_slice(&decrypted).map_err(|e| e.to_string())?)
}

pub fn say_goodbye(state: &AppState) -> Result<Receiver<()>, String> {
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
