//! Núcleo offline-first del POS de prueba.
//!
//! No depende de Tauri ni de ninguna UI. La fuente de verdad es un log de
//! eventos inmutable; el estado (stock, saldos, ventas) se deriva de él.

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
pub mod store;

pub use clock::{Clock, FixedClock, SystemClock};
pub use error::{Error, Result};
pub use events::{EventEnvelope, EventKind, NewEvent};
pub use model::Event;
pub use money::{allocate, line_total, percent_off, split_installments, Cents, Milli};
pub use store::Store;

/// Milisegundos desde la época. Se usa en todo el sistema para fechas.
pub fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Normaliza un texto para buscar: minúsculas, sin acentos, sin espacios extra.
pub fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        let mapped = match ch {
            'á' | 'à' | 'ä' | 'â' | 'Á' | 'À' | 'Ä' | 'Â' => 'a',
            'é' | 'è' | 'ë' | 'ê' | 'É' | 'È' | 'Ë' | 'Ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' | 'Í' | 'Ì' | 'Ï' | 'Î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'Ó' | 'Ò' | 'Ö' | 'Ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' | 'Ú' | 'Ù' | 'Ü' | 'Û' => 'u',
            'ñ' | 'Ñ' => 'n',
            _ => ch,
        };
        for lower in mapped.to_lowercase() {
            out.push(lower);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
