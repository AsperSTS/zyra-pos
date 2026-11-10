//! Núcleo offline-first del POS de prueba.
//!
//! No depende de Tauri ni de ninguna UI. La fuente de verdad es un log de
//! eventos inmutable; el estado (stock, saldos, ventas) se deriva de él.

pub mod auth;
pub mod backup;
pub mod backup_crypto;
pub mod biometric;
pub mod clock;
pub mod db;
pub mod dto;
pub mod error;
pub mod events;
pub mod hlc;
pub mod model;
pub mod money;
pub mod ops;
pub mod projections;
pub mod queries;
pub mod seed;
pub mod seed_year;
mod seed_year_catalog;
pub mod settings_keys;
pub mod store;
pub mod text;

pub use auth::{Actor, Permission, Role};
pub use clock::{Clock, FixedClock, SystemClock};
pub use error::{CoreError, Error, Result};
pub use events::{EventEnvelope, EventKind, NewEvent};
pub use model::Event;
pub use money::{allocate, line_total, percent_off, split_installments, Cents, Milli};
pub use store::Store;
pub use text::{clean, normalize_barcode, search_key, similar, strip_accents, title, upper};

/// Milisegundos desde la época. Se usa en todo el sistema para fechas.
pub fn now_ms() -> i64 {
    clock::SystemClock.now_ms()
}

/// Normaliza un texto para buscar: minúsculas, sin acentos, sin espacios extra.
pub fn normalize(input: &str) -> String {
    text::search_key(input).to_lowercase()
}
