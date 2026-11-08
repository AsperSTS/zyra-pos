//! Importación de datos externos. T5.2a: lector de Firebird 2.x de Eleventa. T5.2b: conversión a eventos v2.

pub mod eleventa;
pub mod fdb;
pub mod tabular;

pub use eleventa::{
    import_eleventa, import_eleventa_into_store, import_eleventa_progress, Control, ImportReport,
};
