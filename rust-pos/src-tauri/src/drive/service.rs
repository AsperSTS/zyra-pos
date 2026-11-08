//! Orquesta la configuración local, el llavero y Drive. Los comandos solo llaman aquí.
//!
//! La configuración vive en `meta` (local de cada equipo): no se sincroniza como evento,
//! porque cada equipo tiene su propio llavero y su propia autorización de Google.

use std::net::TcpListener;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use pos_core::auth::{self, Actor, Permission};
use pos_core::backup_crypto::generate_recovery_code;
use pos_core::store::{meta_get, meta_set};
use pos_core::Store;

use crate::state::lock;
use serde_json::{json, Value};

use super::api::DriveClient;
use super::oauth::{self, ClientCreds, TOKEN_ENDPOINT};
use super::tokens::{SecretStore, RECOVERY_CODE, REFRESH_TOKEN};
use super::{is_due, take_snapshot, upload_snapshot, Frequency};

const K_CLIENT_ID: &str = "drive_client_id";
const K_CLIENT_SECRET: &str = "drive_client_secret";
const K_ENABLED: &str = "drive_enabled";
const K_FREQUENCY: &str = "drive_frequency";
const K_LAST_MS: &str = "drive_last_backup_ms";
const AUTH_TIMEOUT: Duration = Duration::from_secs(180);

fn get(store: &Store, key: &str) -> Result<Option<String>, String> {
    meta_get(&store.conn, key).map_err(|e| e.to_string())
}

fn set(store: &Store, key: &str, value: &str) -> Result<(), String> {
    meta_set(&store.conn, key, value).map_err(|e| e.to_string())
}

/// Guarda el proyecto de Google Cloud del dueño y la frecuencia. Exige `Configuracion` (R60).
pub fn configure(
    actor: &Actor,
    store: &Store,
    client_id: &str,
    client_secret: &str,
    frequency: &str,
    enabled: bool,
) -> Result<(), String> {
    auth::require(actor, Permission::Configuracion, store.clock.now_ms())
        .map_err(|e| e.to_string())?;
    Frequency::parse(frequency).ok_or("La frecuencia debe ser diaria, semanal o mensual.")?;
    if enabled && (client_id.trim().is_empty() || client_secret.trim().is_empty()) {
        return Err("Faltan el ID de cliente y el secreto de Google.".into());
    }
    set(store, K_CLIENT_ID, client_id.trim())?;
    set(store, K_CLIENT_SECRET, client_secret.trim())?;
    set(store, K_FREQUENCY, frequency)?;
    set(store, K_ENABLED, if enabled { "1" } else { "0" })
}

pub fn status(store: &Store, secrets: &dyn SecretStore) -> Result<Value, String> {
    let last: Option<i64> = get(store, K_LAST_MS)?.and_then(|v| v.parse().ok());
    Ok(json!({
        "hasClient": get(store, K_CLIENT_ID)?.is_some_and(|v| !v.is_empty()),
        "connected": secrets.get(REFRESH_TOKEN)?.is_some(),
        "enabled": get(store, K_ENABLED)?.as_deref() == Some("1"),
        "frequency": get(store, K_FREQUENCY)?.unwrap_or_else(|| "weekly".into()),
        "lastBackupMs": last,
    }))
}

fn creds(store: &Store) -> Result<(String, String), String> {
    let id = get(store, K_CLIENT_ID)?.filter(|v| !v.is_empty());
    let secret = get(store, K_CLIENT_SECRET)?.filter(|v| !v.is_empty());
    id.zip(secret)
        .ok_or_else(|| "Primero captura el ID de cliente y el secreto de Google.".to_string())
}

/// Resultado de conectar: el código solo viene la primera vez (se muestra una vez, R73).
pub struct Connected {
    pub new_recovery_code: Option<String>,
}

/// Abre el navegador, espera el permiso y guarda el token en el llavero.
/// No debe llamarse con el candado de la base tomado: espera hasta 3 minutos.
pub fn connect(
    client_id: &str,
    client_secret: &str,
    secrets: &dyn SecretStore,
    open_url: &dyn Fn(&str) -> Result<(), String>,
) -> Result<Connected, String> {
    let (listener, redirect) = oauth::bind_loopback()?;
    let pkce = oauth::new_pkce();
    let state = oauth::new_state();
    open_url(&oauth::auth_url(
        client_id,
        &redirect,
        &pkce.challenge,
        &state,
    )?)?;
    let code = wait(&listener, &state)?;
    let creds = ClientCreds {
        client_id,
        client_secret,
    };
    let tokens = oauth::exchange_code(TOKEN_ENDPOINT, &creds, &code, &pkce.verifier, &redirect)?;
    let refresh = tokens
        .refresh_token
        .ok_or("Google no entregó el permiso permanente. Inténtalo de nuevo.")?;
    secrets.set(REFRESH_TOKEN, &refresh)?;
    let new_recovery_code = if secrets.get(RECOVERY_CODE)?.is_none() {
        let fresh = generate_recovery_code();
        secrets.set(RECOVERY_CODE, &fresh)?;
        Some(fresh)
    } else {
        None
    };
    Ok(Connected { new_recovery_code })
}

fn wait(listener: &TcpListener, state: &str) -> Result<String, String> {
    oauth::wait_for_code(listener, state, AUTH_TIMEOUT)
}

pub fn disconnect(secrets: &dyn SecretStore) -> Result<(), String> {
    secrets.clear(REFRESH_TOKEN)
}

/// Respalda ahora y anota la hora. Devuelve el nombre del archivo en Drive.
/// La base solo se toma para la copia local y para anotar la hora; la subida va sin ella.
pub fn backup_now(
    actor: &Actor,
    store: &Mutex<Store>,
    secrets: &dyn SecretStore,
    work_dir: &Path,
) -> Result<String, String> {
    let refresh = secrets
        .get(REFRESH_TOKEN)?
        .ok_or("Google Drive no está conectado.")?;
    let code = secrets
        .get(RECOVERY_CODE)?
        .ok_or("Falta el código de recuperación en este equipo.")?;
    let (id, secret, snap) = {
        let s = lock(store);
        let (id, secret) = creds(&s)?;
        (id, secret, take_snapshot(actor, &s, work_dir)?)
    };
    let client = DriveClient::new(&id, &secret, &refresh);
    let file = upload_snapshot(snap, &client, &code)?;
    let s = lock(store);
    set(&s, K_LAST_MS, &s.clock.now_ms().to_string())?;
    Ok(file.name)
}

/// ¿Está activo el respaldo automático y ya toca? Para el hilo periódico.
pub fn due_now(store: &Store, secrets: &dyn SecretStore) -> Result<bool, String> {
    if get(store, K_ENABLED)?.as_deref() != Some("1") || secrets.get(REFRESH_TOKEN)?.is_none() {
        return Ok(false);
    }
    let freq = get(store, K_FREQUENCY)?
        .and_then(|f| Frequency::parse(&f))
        .unwrap_or(Frequency::Weekly);
    let last = get(store, K_LAST_MS)?.and_then(|v| v.parse().ok());
    Ok(is_due(freq, last, store.clock.now_ms()))
}

/// Credenciales para conectar. Exige `Configuracion` (R60).
pub fn client_creds(actor: &Actor, store: &Store) -> Result<(String, String), String> {
    auth::require(actor, Permission::Configuracion, store.clock.now_ms())
        .map_err(|e| e.to_string())?;
    creds(store)
}
