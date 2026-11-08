//! Entrada única para la UI: archivo + tipo + mapeo → vista previa o importación (T7.8).

use pos_core::{Actor, Store};
use serde_json::{json, Value};

use super::{
    apply_catalog, apply_customers, catalog_fields, customer_fields, preview_catalog,
    preview_customers, read_table, suggest_mapping, Mapping, Table,
};

fn is_customers(kind: &str) -> bool {
    kind == "customers"
}

fn load(
    bytes: &[u8],
    file_name: &str,
    kind: &str,
    mapping: Option<Mapping>,
) -> Result<(Table, Mapping), String> {
    let table = read_table(bytes, file_name)?;
    let fields = if is_customers(kind) {
        customer_fields()
    } else {
        catalog_fields()
    };
    let mapping = mapping.unwrap_or_else(|| suggest_mapping(fields, &table.headers));
    Ok((table, mapping))
}

/// Encabezados, mapeo y vista previa. Sin columnas obligatorias mapeadas, la vista va vacía
/// (la pantalla deja elegirlas) en lugar de fallar.
pub fn preview_file(
    bytes: &[u8],
    file_name: &str,
    kind: &str,
    mapping: Option<Mapping>,
) -> Result<Value, String> {
    let (table, mapping) = load(bytes, file_name, kind, mapping)?;
    let preview = if is_customers(kind) {
        preview_customers(&table, &mapping).map(|p| json!(p))
    } else {
        preview_catalog(&table, &mapping).map(|p| json!(p))
    };
    let empty = json!({ "total": table.rows.len(), "valid": [], "errors": [] });
    Ok(json!({ "headers": table.headers, "mapping": mapping, "preview": preview.unwrap_or(empty) }))
}

/// Importa los renglones válidos. Solo el dueño (lo exige `apply_*`).
pub fn import_file(
    actor: &Actor,
    store: &mut Store,
    bytes: &[u8],
    file_name: &str,
    kind: &str,
    mapping: Option<Mapping>,
) -> Result<Value, String> {
    let (table, mapping) = load(bytes, file_name, kind, mapping)?;
    let report = if is_customers(kind) {
        apply_customers(actor, store, &preview_customers(&table, &mapping)?.valid)?
    } else {
        apply_catalog(actor, store, &preview_catalog(&table, &mapping)?.valid)?
    };
    serde_json::to_value(report).map_err(|e| e.to_string())
}
