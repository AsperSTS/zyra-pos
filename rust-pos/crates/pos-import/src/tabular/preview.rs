//! Vista previa: aplica el mapeo, normaliza y separa renglones válidos de errores (T7.8).

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use super::parse::{parse_money, parse_qty_milli};
use super::reader::Table;

/// campo → índice de columna.
pub type Mapping = BTreeMap<String, usize>;

pub fn catalog_fields() -> &'static [&'static str] {
    &[
        "name",
        "price",
        "barcode",
        "internal_code",
        "category",
        "cost",
        "stock",
        "min_stock",
        "unit",
    ]
}

pub fn customer_fields() -> &'static [&'static str] {
    &["name", "phone", "note"]
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RowError {
    /// Renglón en el archivo (el encabezado es el 1).
    pub line: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogRow {
    pub line: usize,
    pub name: String,
    pub price_cents: i64,
    pub barcode: Option<String>,
    pub internal_code: Option<String>,
    pub category: Option<String>,
    pub cost_cents: Option<i64>,
    pub stock_milli: Option<i64>,
    pub min_stock_milli: Option<i64>,
    pub unit: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CustomerRow {
    pub line: usize,
    pub name: String,
    pub phone: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Preview<T> {
    pub total: usize,
    pub valid: Vec<T>,
    pub errors: Vec<RowError>,
}

fn cell(row: &[String], map: &Mapping, field: &str) -> Option<String> {
    let text = row.get(*map.get(field)?)?.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn require_fields(map: &Mapping, required: &[&str]) -> Result<(), String> {
    for field in required {
        if !map.contains_key(*field) {
            return Err(format!("Falta indicar la columna de '{field}'."));
        }
    }
    Ok(())
}

pub fn preview_catalog(table: &Table, map: &Mapping) -> Result<Preview<CatalogRow>, String> {
    require_fields(map, &["name", "price"])?;
    let mut seen: HashMap<String, usize> = HashMap::new();
    let (mut valid, mut errors) = (Vec::new(), Vec::new());
    for (i, row) in table.rows.iter().enumerate() {
        let line = i + 2;
        match catalog_row(row, map, line) {
            Ok(parsed) => match duplicate_of(&mut seen, parsed.barcode.as_deref(), line) {
                Some(first) => errors.push(RowError {
                    line,
                    message: format!("Código repetido: ya viene en el renglón {first}."),
                }),
                None => valid.push(parsed),
            },
            Err(message) => errors.push(RowError { line, message }),
        }
    }
    Ok(Preview {
        total: table.rows.len(),
        valid,
        errors,
    })
}

fn duplicate_of(
    seen: &mut HashMap<String, usize>,
    code: Option<&str>,
    line: usize,
) -> Option<usize> {
    let code = code?;
    match seen.get(code) {
        Some(first) => Some(*first),
        None => {
            seen.insert(code.to_string(), line);
            None
        }
    }
}

fn catalog_row(row: &[String], map: &Mapping, line: usize) -> Result<CatalogRow, String> {
    let name = cell(row, map, "name").ok_or("Falta el nombre.")?;
    let price = cell(row, map, "price").ok_or("Falta el precio.")?;
    let price_cents = parse_money(&price).ok_or_else(|| format!("Precio no válido: '{price}'."))?;
    let money = |field: &str| -> Result<Option<i64>, String> {
        cell(row, map, field)
            .map(|t| parse_money(&t).ok_or_else(|| format!("Monto no válido en '{field}': '{t}'.")))
            .transpose()
    };
    let qty = |field: &str| -> Result<Option<i64>, String> {
        cell(row, map, field)
            .map(|t| {
                parse_qty_milli(&t)
                    .ok_or_else(|| format!("Cantidad no válida en '{field}': '{t}'."))
            })
            .transpose()
    };
    Ok(CatalogRow {
        line,
        name,
        price_cents,
        barcode: cell(row, map, "barcode"),
        internal_code: cell(row, map, "internal_code"),
        category: cell(row, map, "category"),
        cost_cents: money("cost")?,
        stock_milli: qty("stock")?,
        min_stock_milli: qty("min_stock")?,
        unit: cell(row, map, "unit"),
    })
}

pub fn preview_customers(table: &Table, map: &Mapping) -> Result<Preview<CustomerRow>, String> {
    require_fields(map, &["name"])?;
    let mut seen: HashMap<String, usize> = HashMap::new();
    let (mut valid, mut errors) = (Vec::new(), Vec::new());
    for (i, row) in table.rows.iter().enumerate() {
        let line = i + 2;
        let Some(name) = cell(row, map, "name") else {
            errors.push(RowError {
                line,
                message: "Falta el nombre.".into(),
            });
            continue;
        };
        let phone = cell(row, map, "phone");
        let key = phone.clone().unwrap_or_else(|| name.to_uppercase());
        if let Some(first) = duplicate_of(&mut seen, Some(&key), line) {
            errors.push(RowError {
                line,
                message: format!("Cliente repetido: ya viene en el renglón {first}."),
            });
            continue;
        }
        valid.push(CustomerRow {
            line,
            name,
            phone,
            note: cell(row, map, "note"),
        });
    }
    Ok(Preview {
        total: table.rows.len(),
        valid,
        errors,
    })
}
