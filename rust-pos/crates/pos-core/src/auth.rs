//! Roles, permisos, actor y autenticación (R47–R50, R59, R60, R64).

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{CoreError, Result};

pub const PIN_ITERATIONS: u32 = 100_000;
pub const MAX_FAILED_ATTEMPTS: i64 = 5;
pub const LOCKOUT_MINUTES: i64 = 5;
pub const SESSION_TIMEOUT_MS: i64 = 15 * 60 * 1000; // 15 minutos (R59)
pub const STEP_UP_TIMEOUT_MS: i64 = 60 * 1000; // 60 segundos (R60)

pub const WEAK_PINS: &[&str] = &[
    "0000", "1111", "2222", "3333", "4444", "5555", "6666", "7777", "8888", "9999", "1234", "4321",
    "1212", "2580", "0123",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Owner,
    Admin,
    Cashier,
}

impl Role {
    pub fn as_str(&self) -> &'static str {
        match self {
            Role::Owner => "owner",
            Role::Admin => "admin",
            Role::Cashier => "cajero",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Role::Owner => "Dueño",
            Role::Admin => "Administrador",
            Role::Cashier => "Cajero",
        }
    }
}

impl std::str::FromStr for Role {
    type Err = ();

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.trim().to_lowercase().as_str() {
            "owner" | "dueño" | "dueno" => Ok(Role::Owner),
            "admin" | "administrador" => Ok(Role::Admin),
            "cajero" | "cashier" => Ok(Role::Cashier),
            _ => Err(()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    Vender,
    CobrarFiado,
    CrearFiado,
    CrearCredito,
    AltaRapidaProducto,
    EditarProducto,
    EntradaStock,
    CambiarPrecio,
    VerReportes,
    VerInsights,
    RegistrarGasto,
    Exportar,
    GestionarUsuarios,
    CancelarVenta,
    ImprimirCodigos,
    AbrirCaja,
    CerrarCaja,
    VerCortes,
    MovimientoCaja,
    Configuracion,
    Respaldar,
    RestaurarRespaldo,
    TransferirPropiedad,
    Revertir,
}

impl Permission {
    pub fn as_str(&self) -> &'static str {
        match self {
            Permission::Vender => "vender",
            Permission::CobrarFiado => "cobrar_fiado",
            Permission::CrearFiado => "crear_fiado",
            Permission::CrearCredito => "crear_credito",
            Permission::AltaRapidaProducto => "alta_rapida_producto",
            Permission::EditarProducto => "editar_producto",
            Permission::EntradaStock => "entrada_stock",
            Permission::CambiarPrecio => "cambiar_precio",
            Permission::VerReportes => "ver_reportes",
            Permission::VerInsights => "ver_insights",
            Permission::RegistrarGasto => "registrar_gasto",
            Permission::Exportar => "exportar",
            Permission::GestionarUsuarios => "gestionar_usuarios",
            Permission::CancelarVenta => "cancelar_venta",
            Permission::ImprimirCodigos => "imprimir_codigos",
            Permission::AbrirCaja => "abrir_caja",
            Permission::CerrarCaja => "cerrar_caja",
            Permission::VerCortes => "ver_cortes",
            Permission::MovimientoCaja => "movimiento_caja",
            Permission::Configuracion => "configuracion",
            Permission::Respaldar => "respaldar",
            Permission::RestaurarRespaldo => "restaurar_respaldo",
            Permission::TransferirPropiedad => "transferir_propiedad",
            Permission::Revertir => "revertir",
        }
    }
}

const ADMIN_PERMISSIONS: &[Permission] = &[
    Permission::Vender,
    Permission::CobrarFiado,
    Permission::CrearFiado,
    Permission::CrearCredito,
    Permission::AltaRapidaProducto,
    Permission::EditarProducto,
    Permission::EntradaStock,
    Permission::CambiarPrecio,
    Permission::VerReportes,
    Permission::VerInsights,
    Permission::RegistrarGasto,
    Permission::Exportar,
    Permission::GestionarUsuarios,
    Permission::CancelarVenta,
    Permission::ImprimirCodigos,
    Permission::AbrirCaja,
    Permission::CerrarCaja,
    Permission::VerCortes,
    Permission::MovimientoCaja,
    Permission::Configuracion,
    Permission::Respaldar,
];

const OWNER_PERMISSIONS: &[Permission] = &[
    Permission::Vender,
    Permission::CobrarFiado,
    Permission::CrearFiado,
    Permission::CrearCredito,
    Permission::AltaRapidaProducto,
    Permission::EditarProducto,
    Permission::EntradaStock,
    Permission::CambiarPrecio,
    Permission::VerReportes,
    Permission::VerInsights,
    Permission::RegistrarGasto,
    Permission::Exportar,
    Permission::GestionarUsuarios,
    Permission::CancelarVenta,
    Permission::ImprimirCodigos,
    Permission::AbrirCaja,
    Permission::CerrarCaja,
    Permission::VerCortes,
    Permission::MovimientoCaja,
    Permission::Configuracion,
    Permission::Respaldar,
    Permission::RestaurarRespaldo,
    Permission::TransferirPropiedad,
    Permission::Revertir,
];

const CASHIER_PERMISSIONS: &[Permission] = &[
    Permission::Vender,
    Permission::CobrarFiado,
    Permission::CrearFiado,
    Permission::AltaRapidaProducto,
    Permission::AbrirCaja,
    Permission::CerrarCaja,
];

pub fn permissions(role: Role) -> &'static [Permission] {
    match role {
        Role::Owner => OWNER_PERMISSIONS,
        Role::Admin => ADMIN_PERMISSIONS,
        Role::Cashier => CASHIER_PERMISSIONS,
    }
}

pub const RISKY: &[Permission] = &[
    Permission::CancelarVenta,
    Permission::CambiarPrecio,
    Permission::CerrarCaja,
    Permission::MovimientoCaja,
    Permission::EntradaStock,
    Permission::GestionarUsuarios,
    Permission::Configuracion,
    Permission::RestaurarRespaldo,
    Permission::TransferirPropiedad,
    Permission::Revertir,
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Actor {
    pub user_id: String,
    pub name: String,
    pub role: Role,
    pub session_started_ms: i64,
    pub last_seen_ms: i64,
    pub step_up_ms: Option<i64>,
}

impl Actor {
    pub fn new(
        user_id: impl Into<String>,
        name: impl Into<String>,
        role: Role,
        now_ms: i64,
    ) -> Self {
        Self {
            user_id: user_id.into(),
            name: name.into(),
            role,
            session_started_ms: now_ms,
            last_seen_ms: now_ms,
            step_up_ms: None,
        }
    }

    pub fn system() -> Self {
        Self::system_at(crate::now_ms())
    }

    pub fn system_at(now: i64) -> Self {
        Self {
            user_id: "usr_system".into(),
            name: "SISTEMA".into(),
            role: Role::Owner,
            session_started_ms: now,
            last_seen_ms: now,
            step_up_ms: Some(now),
        }
    }

    pub fn with_step_up(mut self, step_up_ms: i64) -> Self {
        self.step_up_ms = Some(step_up_ms);
        self
    }

    pub fn touch(&mut self, now_ms: i64) {
        self.last_seen_ms = now_ms;
    }

    pub fn renew_step_up(&mut self, now_ms: i64) {
        self.last_seen_ms = now_ms;
        self.step_up_ms = Some(now_ms);
    }

    pub fn can(&self, perm: Permission) -> bool {
        permissions(self.role).contains(&perm)
    }

    pub fn is_admin(&self) -> bool {
        matches!(self.role, Role::Owner | Role::Admin)
    }
}

pub fn check_reauth(actor: &Actor, now_ms: i64) -> Result<()> {
    match actor.step_up_ms {
        Some(t) if now_ms.saturating_sub(t) <= STEP_UP_TIMEOUT_MS => Ok(()),
        _ => Err(CoreError::StepUpRequired),
    }
}

pub fn require(actor: &Actor, perm: Permission, now_ms: i64) -> Result<()> {
    require_at(actor, perm, now_ms)
}

pub fn require_at(actor: &Actor, perm: Permission, now_ms: i64) -> Result<()> {
    // R59: Expiración por 15 minutos sin uso
    if now_ms.saturating_sub(actor.last_seen_ms) > SESSION_TIMEOUT_MS {
        return Err(CoreError::SessionExpired);
    }

    // R47, R48: Revisión estricta de permisos en el núcleo
    if !actor.can(perm) {
        return Err(CoreError::Permission(format!(
            "El rol {} no tiene permiso para '{}'.",
            actor.role.label(),
            perm.as_str()
        )));
    }

    // R60: Reautenticación para operaciones riesgosas
    if RISKY.contains(&perm) {
        check_reauth(actor, now_ms)?;
    }

    Ok(())
}

// ── Criptografía del PIN (PBKDF2-HMAC-SHA256, 100 000 iteraciones) ────────

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k_pad = [0u8; 64];
    if key.len() > 64 {
        let digest = Sha256::digest(key);
        k_pad[..32].copy_from_slice(&digest);
    } else {
        k_pad[..key.len()].copy_from_slice(key);
    }

    let mut inner_pad = [0u8; 64];
    let mut outer_pad = [0u8; 64];
    for i in 0..64 {
        inner_pad[i] = k_pad[i] ^ 0x36;
        outer_pad[i] = k_pad[i] ^ 0x5c;
    }

    let mut inner = Sha256::new();
    inner.update(inner_pad);
    inner.update(data);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(outer_pad);
    outer.update(inner_hash);
    outer.finalize().into()
}

pub fn pbkdf2_hmac_sha256(secret: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut initial = Vec::with_capacity(salt.len() + 4);
    initial.extend_from_slice(salt);
    initial.extend_from_slice(&1u32.to_be_bytes());

    let mut u = hmac_sha256(secret, &initial);
    let mut result = u;

    for _ in 1..iterations {
        u = hmac_sha256(secret, &u);
        for i in 0..32 {
            result[i] ^= u[i];
        }
    }

    result
}

pub fn validate_pin(pin: &str) -> Result<()> {
    if pin.len() != 4 || !pin.chars().all(|c| c.is_ascii_digit()) {
        return Err(CoreError::Auth("El PIN debe tener 4 dígitos.".into()));
    }
    if WEAK_PINS.contains(&pin) {
        return Err(CoreError::WeakPin(
            "Ese PIN es demasiado obvio. Elija uno que no sea fácil de adivinar.".into(),
        ));
    }
    Ok(())
}

pub fn hash_pin(pin: &str, salt: Option<&str>) -> (String, String) {
    let salt_str = match salt {
        Some(s) => s.to_string(),
        None => {
            let mut buf = [0u8; 16];
            rand::fill(&mut buf);
            hex::encode(buf)
        }
    };

    let digest = pbkdf2_hmac_sha256(pin.as_bytes(), salt_str.as_bytes(), PIN_ITERATIONS);
    (hex::encode(digest), salt_str)
}

pub fn format_pin_hash(digest: &str, salt: &str) -> String {
    format!("{digest}:{salt}")
}

pub fn verify_pin(pin: &str, stored_hash: &str) -> bool {
    let (expected_digest, salt) = if let Some((d, s)) = stored_hash.split_once(':') {
        (d, s)
    } else if let Some((d, s)) = stored_hash.split_once('$') {
        (d, s)
    } else {
        return false;
    };

    let (candidate, _) = hash_pin(pin, Some(salt));
    constant_time_eq(candidate.as_bytes(), expected_digest.as_bytes())
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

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

    let user = crate::queries::users::get_user_by_id(conn, user_id_or_username)?.or_else(|| {
        let u_upper = crate::text::upper(user_id_or_username);
        crate::queries::users::get_user_by_username(conn, &u_upper)
            .ok()
            .flatten()
    });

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
        let remaining = MAX_FAILED_ATTEMPTS - user_failures.max(device_failures) - 1;
        if remaining > 0 && remaining <= 2 {
            return Err(CoreError::Auth(format!(
                "Usuario o PIN incorrectos. Quedan {remaining} intentos."
            )));
        }
        return Err(CoreError::Auth("Usuario o PIN incorrectos.".into()));
    };

    if !u.active {
        record_login_attempt(conn, &u.username, device_id, false, now_ms)?;
        return Err(CoreError::Auth("Usuario inactivo.".into()));
    }

    if !verify_pin(pin, &u.pin_hash) {
        record_login_attempt(conn, &u.username, device_id, false, now_ms)?;
        let failures = user_failures.max(device_failures);
        let remaining = MAX_FAILED_ATTEMPTS - failures - 1;
        if remaining > 0 && remaining <= 2 {
            return Err(CoreError::Auth(format!(
                "Usuario o PIN incorrectos. Quedan {remaining} intentos."
            )));
        }
        return Err(CoreError::Auth("Usuario o PIN incorrectos.".into()));
    }

    clear_failures(conn, &u.username)?;
    clear_failures(conn, &u.id)?;
    if !device_id.is_empty() {
        clear_device_failures(conn, device_id)?;
    }

    Ok(u)
}

#[cfg(test)]
mod tests;
