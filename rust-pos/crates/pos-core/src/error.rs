use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("base de datos: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("archivos: {0}")]
    Io(#[from] std::io::Error),
    #[error("datos: {0}")]
    Json(#[from] serde_json::Error),
    #[error("permiso denegado: {0}")]
    Permission(String),
    #[error("reautenticación requerida")]
    StepUpRequired,
    #[error("sesión expirada por inactividad")]
    SessionExpired,
    #[error("demasiados intentos fallidos: cuenta bloqueada temporalmente")]
    AccountLocked,
    #[error("PIN débil: {0}")]
    WeakPin(String),
    #[error("error de autenticación: {0}")]
    Auth(String),
    #[error("{0}")]
    Msg(String),
}

pub type Error = CoreError;
pub type Result<T> = std::result::Result<T, CoreError>;

impl CoreError {
    pub fn msg(text: impl Into<String>) -> Self {
        Self::Msg(text.into())
    }
}
