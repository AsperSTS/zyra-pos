//! Huella y rostro como atajo del PIN (R59–R61).
//!
//! La app nunca guarda la huella: la valida el sistema operativo. Aquí solo se lleva la cuenta local:
//! qué usuarios activaron el atajo en ESTE equipo y cuántas veces seguidas falló el sensor.
//! Son datos del equipo (tabla `meta`), no eventos: no se sincronizan.

use rusqlite::params;

use crate::error::{CoreError, Result};
use crate::store::{meta_get, meta_set, Store};

/// Fallos seguidos del sensor tras los cuales solo sirve el PIN.
pub const MAX_FAILURES: u32 = 3;

fn enabled_key(user_id: &str) -> String {
    format!("biometric_enabled:{user_id}")
}

fn failures_key(user_id: &str) -> String {
    format!("biometric_failures:{user_id}")
}

/// Activa el atajo para el usuario en este equipo. Se liga al `device_id`: si la base se restaura en
/// otro teléfono, la identidad cambia y el atajo queda apagado (R61: solo donde ya entró con PIN).
pub fn enable(store: &Store, user_id: &str) -> Result<()> {
    meta_set(&store.conn, &enabled_key(user_id), &store.device_id)?;
    reset_failures(store, user_id)
}

pub fn disable(store: &Store, user_id: &str) -> Result<()> {
    store.conn.execute(
        "DELETE FROM meta WHERE key IN (?1, ?2)",
        params![enabled_key(user_id), failures_key(user_id)],
    )?;
    Ok(())
}

pub fn is_enabled(store: &Store, user_id: &str) -> Result<bool> {
    Ok(meta_get(&store.conn, &enabled_key(user_id))?.as_deref() == Some(store.device_id.as_str()))
}

pub fn failures(store: &Store, user_id: &str) -> Result<u32> {
    let value = meta_get(&store.conn, &failures_key(user_id))?;
    Ok(value.and_then(|v| v.parse().ok()).unwrap_or(0))
}

/// Suma un fallo del sensor y devuelve el total seguido.
pub fn record_failure(store: &Store, user_id: &str) -> Result<u32> {
    let total = failures(store, user_id)?.saturating_add(1);
    meta_set(&store.conn, &failures_key(user_id), &total.to_string())?;
    Ok(total)
}

pub fn reset_failures(store: &Store, user_id: &str) -> Result<()> {
    store.conn.execute(
        "DELETE FROM meta WHERE key = ?1",
        params![failures_key(user_id)],
    )?;
    Ok(())
}

/// ¿Se puede intentar con el sensor? No si el atajo está apagado o el sensor ya falló 3 veces (R59).
pub fn ensure_can_try(store: &Store, user_id: &str) -> Result<()> {
    if !is_enabled(store, user_id)? {
        return Err(CoreError::Auth(
            "La huella no está activada en este equipo. Use su PIN.".into(),
        ));
    }
    if failures(store, user_id)? >= MAX_FAILURES {
        return Err(CoreError::Auth(
            "Huella bloqueada tras 3 intentos fallidos. Ingrese su PIN.".into(),
        ));
    }
    Ok(())
}
