//! Bloqueo por fuerza bruta (R50): intentos fallidos por usuario y por equipo en `login_attempts`.

use rusqlite::{params, Connection};

use super::*;

// ── Bloqueo por fuerza bruta (R50, tabla local `login_attempts`) ───────────

pub fn ensure_login_attempts_table(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS login_attempts (
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            username   TEXT NOT NULL,
            device_id  TEXT NOT NULL DEFAULT '',
            success    INTEGER NOT NULL,
            attempt_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS ix_login_attempts_user ON login_attempts(username, attempt_at);",
    )?;
    let _ = conn.execute(
        "ALTER TABLE login_attempts ADD COLUMN device_id TEXT NOT NULL DEFAULT ''",
        [],
    );
    let _ = conn.execute(
        "CREATE INDEX IF NOT EXISTS ix_login_attempts_device ON login_attempts(device_id, attempt_at)",
        [],
    );
    Ok(())
}

pub fn recent_failures(conn: &Connection, username: &str, now_ms: i64) -> Result<i64> {
    ensure_login_attempts_table(conn)?;
    let cutoff = now_ms - (LOCKOUT_MINUTES * 60 * 1000);
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM login_attempts
         WHERE username = ?1 AND success = 0 AND attempt_at >= ?2",
        params![username, cutoff],
        |row| row.get(0),
    )?;
    Ok(count)
}

pub fn recent_failures_for_device(conn: &Connection, device_id: &str, now_ms: i64) -> Result<i64> {
    if device_id.is_empty() {
        return Ok(0);
    }
    ensure_login_attempts_table(conn)?;
    let cutoff = now_ms - (LOCKOUT_MINUTES * 60 * 1000);
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM login_attempts
         WHERE device_id = ?1 AND success = 0 AND attempt_at >= ?2",
        params![device_id, cutoff],
        |row| row.get(0),
    )?;
    Ok(count)
}

pub fn record_login_attempt(
    conn: &Connection,
    username: &str,
    device_id: &str,
    success: bool,
    now_ms: i64,
) -> Result<()> {
    ensure_login_attempts_table(conn)?;
    conn.execute(
        "INSERT INTO login_attempts (username, device_id, success, attempt_at) VALUES (?1, ?2, ?3, ?4)",
        params![username, device_id, success as i64, now_ms],
    )?;
    Ok(())
}

pub fn clear_failures(conn: &Connection, username: &str) -> Result<()> {
    ensure_login_attempts_table(conn)?;
    conn.execute(
        "DELETE FROM login_attempts WHERE username = ?1",
        params![username],
    )?;
    Ok(())
}

pub fn clear_device_failures(conn: &Connection, device_id: &str) -> Result<()> {
    if device_id.is_empty() {
        return Ok(());
    }
    ensure_login_attempts_table(conn)?;
    conn.execute(
        "DELETE FROM login_attempts WHERE device_id = ?1",
        params![device_id],
    )?;
    Ok(())
}

/// Busca por id y, si no hay, por nombre de usuario (sin importar mayúsculas).
fn find_user(conn: &Connection, key: &str) -> Result<Option<crate::queries::users::UserRow>> {
    Ok(
        crate::queries::users::get_user_by_id(conn, key)?.or_else(|| {
            crate::queries::users::get_user_by_username(conn, &crate::text::upper(key))
                .ok()
                .flatten()
        }),
    )
}

/// Error de credenciales; con 1 o 2 intentos restantes avisa cuántos quedan.
fn wrong_credentials(failures_before: i64) -> CoreError {
    let remaining = MAX_FAILED_ATTEMPTS - failures_before - 1;
    if remaining > 0 && remaining <= 2 {
        let restantes = if remaining == 1 {
            "Queda 1 intento".to_string()
        } else {
            format!("Quedan {remaining} intentos")
        };
        return CoreError::Auth(format!("Usuario o PIN incorrectos. {restantes}."));
    }
    CoreError::Auth("Usuario o PIN incorrectos.".into())
}

/// R50: Verifica PIN con protección anti-fuerza bruta en login, step-up y biométrico.
/// 5 intentos fallidos en 5 minutos bloquean la cuenta durante 5 minutos.
pub fn verify_user_pin_with_lockout(
    conn: &Connection,
    user_id_or_username: &str,
    pin: &str,
    device_id: &str,
    now_ms: i64,
) -> Result<crate::queries::users::UserRow> {
    ensure_login_attempts_table(conn)?;

    let user = find_user(conn, user_id_or_username)?;

    let tracking_user = match &user {
        Some(u) => u.username.as_str(),
        None => user_id_or_username,
    };

    let user_failures = recent_failures(conn, tracking_user, now_ms)?;
    let device_failures = if !device_id.is_empty() {
        recent_failures_for_device(conn, device_id, now_ms)?
    } else {
        0
    };

    if user_failures >= MAX_FAILED_ATTEMPTS || device_failures >= MAX_FAILED_ATTEMPTS {
        return Err(CoreError::AccountLocked);
    }

    let Some(u) = user else {
        record_login_attempt(conn, tracking_user, device_id, false, now_ms)?;
        return Err(wrong_credentials(user_failures.max(device_failures)));
    };

    if !u.active {
        record_login_attempt(conn, &u.username, device_id, false, now_ms)?;
        return Err(CoreError::Auth("Usuario inactivo.".into()));
    }

    if !verify_pin(pin, &u.pin_hash) {
        record_login_attempt(conn, &u.username, device_id, false, now_ms)?;
        return Err(wrong_credentials(user_failures.max(device_failures)));
    }

    clear_failures(conn, &u.username)?;
    clear_failures(conn, &u.id)?;
    if !device_id.is_empty() {
        clear_device_failures(conn, device_id)?;
    }

    Ok(u)
}
