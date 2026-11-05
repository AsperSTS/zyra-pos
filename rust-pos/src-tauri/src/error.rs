//! Errores estables y serializables entre el backend de Tauri y la UI.
//!
//! Cada error contiene un código snake_case estable (`code`) y un mensaje legible (`message`).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppError {
    pub code: String,
    pub message: String,
}

impl AppError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    pub fn permission_denied(msg: impl Into<String>) -> Self {
        Self::new("permission_denied", msg)
    }

    pub fn cash_closed(msg: impl Into<String>) -> Self {
        Self::new("cash_closed", msg)
    }

    pub fn insufficient_cash(msg: impl Into<String>) -> Self {
        Self::new("insufficient_cash", msg)
    }

    pub fn session_expired() -> Self {
        Self::new("session_expired", "La sesión ha expirado por inactividad.")
    }

    pub fn step_up_required() -> Self {
        Self::new(
            "step_up_required",
            "Operación riesgosa: reautenticación con PIN requerida.",
        )
    }

    pub fn not_found(msg: impl Into<String>) -> Self {
        Self::new("not_found", msg)
    }

    pub fn invalid_input(msg: impl Into<String>) -> Self {
        Self::new("invalid_input", msg)
    }

    pub fn internal(msg: impl Into<String>) -> Self {
        Self::new("internal_error", msg)
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}]: {}", self.code, self.message)
    }
}

impl std::error::Error for AppError {}

impl From<pos_core::CoreError> for AppError {
    fn from(err: pos_core::CoreError) -> Self {
        match err {
            pos_core::CoreError::Permission(msg) => Self::permission_denied(msg),
            pos_core::CoreError::SessionExpired => Self::session_expired(),
            pos_core::CoreError::StepUpRequired => Self::step_up_required(),
            pos_core::CoreError::AccountLocked => Self::new(
                "account_locked",
                "Cuenta bloqueada por demasiados intentos fallidos.",
            ),
            pos_core::CoreError::WeakPin(msg) => Self::new("weak_pin", msg),
            pos_core::CoreError::Auth(msg) => Self::new("auth_error", msg),
            pos_core::CoreError::Msg(msg) => {
                if msg.contains("caja cerrada") || msg.contains("Abra la caja") {
                    Self::cash_closed(msg)
                } else if msg.contains("no alcanza") || msg.contains("insuficiente") {
                    Self::insufficient_cash(msg)
                } else if msg.contains("no encontrado") || msg.contains("no existe") {
                    Self::not_found(msg)
                } else {
                    Self::invalid_input(msg)
                }
            }
            other => Self::internal(other.to_string()),
        }
    }
}

impl From<String> for AppError {
    fn from(s: String) -> Self {
        if s.contains("caja cerrada") || s.contains("Abra la caja") {
            Self::cash_closed(s)
        } else if s.contains("no alcanza") || s.contains("insuficiente") {
            Self::insufficient_cash(s)
        } else if s.contains("permiso") || s.contains("permission") {
            Self::permission_denied(s)
        } else {
            Self::invalid_input(s)
        }
    }
}

impl From<&str> for AppError {
    fn from(s: &str) -> Self {
        Self::from(s.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializacion_de_app_error_a_json() {
        let err = AppError::permission_denied("No tienes permiso");
        let val = serde_json::to_value(&err).unwrap();
        assert_eq!(val["code"], "permission_denied");
        assert_eq!(val["message"], "No tienes permiso");
    }

    #[test]
    fn conversion_desde_core_error() {
        let core = pos_core::CoreError::SessionExpired;
        let app: AppError = core.into();
        assert_eq!(app.code, "session_expired");
    }
}
