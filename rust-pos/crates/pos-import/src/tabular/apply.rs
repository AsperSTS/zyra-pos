//! Aplica una vista previa ya validada usando las operaciones normales del núcleo (T7.8).

use pos_core::ops::{upsert_customer, upsert_product, CustomerInput, ProductInput};
use pos_core::queries::find_product;
use pos_core::{Actor, Role, Store};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;

use super::preview::{CatalogRow, CustomerRow, RowError};

#[derive(Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApplyReport {
    pub created: usize,
    pub updated: usize,
    pub failed: Vec<RowError>,
}

fn require_owner(actor: &Actor) -> Result<(), String> {
    if actor.role == Role::Owner {
        Ok(())
    } else {
        Err("Solo el dueño puede importar archivos.".into())
    }
}

/// Productos con el mismo código se actualizan (nombre, precio, costo…) sin tocar su inventario.
pub fn apply_catalog(
    actor: &Actor,
    store: &mut Store,
    rows: &[CatalogRow],
) -> Result<ApplyReport, String> {
    require_owner(actor)?;
    let mut report = ApplyReport::default();
    for row in rows {
        let existing = match row.barcode.as_deref() {
            Some(code) => find_product(&store.conn, code).map_err(|e| e.to_string())?,
            None => None,
        };
        let id = existing
            .as_ref()
            .and_then(|p| p.get("id"))
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let is_update = id.is_some();
        let input = ProductInput {
            id,
            barcode: row.barcode.clone(),
            internal_code: row.internal_code.clone(),
            name: row.name.clone(),
            category: row.category.clone(),
            price_cents: row.price_cents,
            cost_cents: row.cost_cents,
            unit: row.unit.clone(),
            stock_min_milli: row.min_stock_milli,
            initial_stock_milli: if is_update { None } else { row.stock_milli },
            ..ProductInput::default()
        };
        match upsert_product(actor, store, input) {
            Ok(_) if is_update => report.updated += 1,
            Ok(_) => report.created += 1,
            Err(e) => report.failed.push(RowError {
                line: row.line,
                message: e.to_string(),
            }),
        }
    }
    Ok(report)
}

/// Clientes con el mismo teléfono (o, sin teléfono, el mismo nombre) se actualizan.
pub fn apply_customers(
    actor: &Actor,
    store: &mut Store,
    rows: &[CustomerRow],
) -> Result<ApplyReport, String> {
    require_owner(actor)?;
    let mut report = ApplyReport::default();
    for row in rows {
        let id: Option<String> = store
            .conn
            .query_row(
                "SELECT id FROM customers WHERE (?1 IS NOT NULL AND phone = ?1) OR (?1 IS NULL AND UPPER(name) = UPPER(?2)) LIMIT 1",
                params![row.phone, row.name],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let is_update = id.is_some();
        let input = CustomerInput {
            id,
            name: row.name.clone(),
            phone: row.phone.clone(),
            note: row.note.clone(),
            ..CustomerInput::default()
        };
        match upsert_customer(actor, store, input) {
            Ok(_) if is_update => report.updated += 1,
            Ok(_) => report.created += 1,
            Err(e) => report.failed.push(RowError {
                line: row.line,
                message: e.to_string(),
            }),
        }
    }
    Ok(report)
}
