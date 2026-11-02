use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("base de datos: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("datos: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Msg(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn msg(text: impl Into<String>) -> Self {
        Self::Msg(text.into())
    }
}
