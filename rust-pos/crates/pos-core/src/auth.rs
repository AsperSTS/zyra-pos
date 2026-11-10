//! Roles, permisos, actor y autenticación (R47–R50, R59, R60, R64).

use serde::{Deserialize, Serialize};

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

mod lockout;
mod pin;

pub use lockout::*;
pub use pin::*;

#[cfg(test)]
mod tests;
