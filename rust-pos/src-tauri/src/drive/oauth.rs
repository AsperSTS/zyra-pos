//! OAuth 2.0 para app de escritorio con PKCE y redirección a `127.0.0.1` (R73).
//!
//! Solo el permiso `drive.file`: la app ve únicamente los archivos que ella crea.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use reqwest::Url;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

pub const AUTH_ENDPOINT: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const TOKEN_ENDPOINT: &str = "https://oauth2.googleapis.com/token";
pub const SCOPE: &str = "https://www.googleapis.com/auth/drive.file";

const PAGE_OK: &str = "<html><body style=\"font-family:sans-serif\"><h2>Listo</h2>\
<p>Zyra quedó conectado a Google Drive. Ya puedes cerrar esta pestaña.</p></body></html>";
const PAGE_ERR: &str = "<html><body style=\"font-family:sans-serif\"><h2>No se pudo conectar</h2>\
<p>Regresa a Zyra e inténtalo de nuevo.</p></body></html>";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
}

fn random_token(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::rng().fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

pub fn challenge_for(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

pub fn new_pkce() -> Pkce {
    let verifier = random_token(48);
    let challenge = challenge_for(&verifier);
    Pkce {
        verifier,
        challenge,
    }
}

pub fn new_state() -> String {
    random_token(24)
}

pub fn auth_url(
    client_id: &str,
    redirect_uri: &str,
    challenge: &str,
    state: &str,
) -> Result<String, String> {
    let params = [
        ("client_id", client_id),
        ("redirect_uri", redirect_uri),
        ("response_type", "code"),
        ("scope", SCOPE),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256"),
        ("state", state),
        ("access_type", "offline"),
        ("prompt", "consent"),
    ];
    Url::parse_with_params(AUTH_ENDPOINT, params)
        .map(|u| u.to_string())
        .map_err(|e| e.to_string())
}

/// Abre el puerto local (aleatorio) donde Google devuelve el código.
pub fn bind_loopback() -> Result<(TcpListener, String), String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    Ok((listener, format!("http://127.0.0.1:{port}/")))
}

/// Extrae el código del primer renglón `GET /?code=…&state=…`. Valida `state`.
pub fn parse_callback(request_line: &str, expected_state: &str) -> Result<String, String> {
    let target = request_line
        .split_whitespace()
        .nth(1)
        .ok_or("Respuesta de Google no válida.")?;
    let url = Url::parse(&format!("http://127.0.0.1{target}")).map_err(|e| e.to_string())?;
    let mut code = None;
    let mut state = String::new();
    let mut error = None;
    for (k, v) in url.query_pairs() {
        match k.as_ref() {
            "code" => code = Some(v.into_owned()),
            "state" => state = v.into_owned(),
            "error" => error = Some(v.into_owned()),
            _ => {}
        }
    }
    if let Some(e) = error {
        return Err(format!("Google rechazó el permiso: {e}"));
    }
    if !bool::from(state.as_bytes().ct_eq(expected_state.as_bytes())) {
        return Err("La respuesta no corresponde a esta conexión.".into());
    }
    code.ok_or_else(|| "Google no devolvió el código.".to_string())
}

/// Espera una sola visita al puerto local y responde una página breve.
pub fn wait_for_code(
    listener: &TcpListener,
    expected_state: &str,
    timeout: Duration,
) -> Result<String, String> {
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let started = Instant::now();
    loop {
        match listener.accept() {
            Ok((mut stream, _)) => {
                stream.set_nonblocking(false).map_err(|e| e.to_string())?;
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .map_err(|e| e.to_string())?;
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).map_err(|e| e.to_string())?;
                let text = String::from_utf8_lossy(buf.get(..n).unwrap_or_default());
                let line = text.lines().next().unwrap_or_default();
                let result = parse_callback(line, expected_state);
                let body = if result.is_ok() { PAGE_OK } else { PAGE_ERR };
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
                return result;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if started.elapsed() >= timeout {
                    return Err("Se acabó el tiempo para autorizar en Google.".into());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct TokenResponse {
    pub access_token: String,
    pub refresh_token: Option<String>,
}

fn form_body(pairs: &[(&str, &str)]) -> Result<String, String> {
    let url = Url::parse_with_params("http://localhost/", pairs).map_err(|e| e.to_string())?;
    Ok(url.query().unwrap_or_default().to_string())
}

fn post_token(endpoint: &str, pairs: &[(&str, &str)]) -> Result<TokenResponse, String> {
    let resp = reqwest::blocking::Client::new()
        .post(endpoint)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form_body(pairs)?)
        .timeout(Duration::from_secs(30))
        .send()
        .map_err(|e| format!("Sin conexión con Google: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Google rechazó la solicitud ({}).", resp.status()));
    }
    resp.json::<TokenResponse>().map_err(|e| e.to_string())
}

pub struct ClientCreds<'a> {
    pub client_id: &'a str,
    pub client_secret: &'a str,
}

pub fn exchange_code(
    endpoint: &str,
    creds: &ClientCreds<'_>,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> Result<TokenResponse, String> {
    post_token(
        endpoint,
        &[
            ("client_id", creds.client_id),
            ("client_secret", creds.client_secret),
            ("code", code),
            ("code_verifier", verifier),
            ("grant_type", "authorization_code"),
            ("redirect_uri", redirect_uri),
        ],
    )
}

pub fn refresh_access_token(
    endpoint: &str,
    creds: &ClientCreds<'_>,
    refresh_token: &str,
) -> Result<TokenResponse, String> {
    post_token(
        endpoint,
        &[
            ("client_id", creds.client_id),
            ("client_secret", creds.client_secret),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token"),
        ],
    )
}
