//! Importación de catálogo y clientes desde CSV o Excel (T7.8, "softwares tradicionales").
//!
//! Flujo: leer el archivo → proponer el mapeo de columnas → vista previa con errores por
//! renglón → aplicar. Los productos que ya existen (mismo código) se actualizan sin tocar
//! su inventario; los clientes se identifican por teléfono o nombre.

mod apply;
mod parse;
mod preview;
mod reader;
mod session;

pub use apply::{apply_catalog, apply_customers, ApplyReport};
pub use parse::{parse_money, parse_qty_milli, suggest_mapping};
pub use preview::{
    catalog_fields, customer_fields, preview_catalog, preview_customers, CatalogRow, CustomerRow,
    Mapping, Preview, RowError,
};
pub use reader::{read_table, Table};
pub use session::{import_file, preview_file};
