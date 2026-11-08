//! Proyección del catálogo de productos y códigos de barras.
//!
//! Maneja resolución LWW (Last-Write-Wins) a nivel de campo mediante `product_fields_hlc`.

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::model::Event;

pub fn apply_field_lww<T: rusqlite::ToSql>(
    conn: &Connection,
    product_id: &str,
    field_name: &str,
    hlc: &str,
    value: T,
    column_name: &str,
) -> Result<bool> {
    let affected = conn.execute(
        "INSERT INTO product_fields_hlc (product_id, field_name, hlc)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(product_id, field_name) DO UPDATE SET
             hlc = excluded.hlc
         WHERE excluded.hlc > product_fields_hlc.hlc",
        params![product_id, field_name, hlc],
    )?;
    if affected > 0 {
        let sql = format!(
            "UPDATE products SET {column_name} = ?1, updated_hlc = CASE WHEN ?2 > updated_hlc THEN ?2 ELSE updated_hlc END WHERE id = ?3"
        );
        conn.execute(&sql, params![value, hlc, product_id])?;
        Ok(true)
    } else {
        Ok(false)
    }
}

pub fn apply_product_created(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let id = p
        .get("product_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta product_id"))?;
    let barcode = p.get("barcode").and_then(Value::as_str).unwrap_or("");
    let name = p.get("name").and_then(Value::as_str).unwrap_or("");
    let search_name = p.get("search_name").and_then(Value::as_str).unwrap_or("");
    let price_cents = p.get("price_cents").and_then(Value::as_i64).unwrap_or(0);

    conn.execute(
        "INSERT OR IGNORE INTO products
            (id, barcode, internal_code, name, search_name, category, price_cents,
             cost_cents, unit, stock_min_milli, active, sat_key, sat_unit, updated_hlc)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            id,
            barcode,
            p.get("internal_code").and_then(Value::as_str),
            name,
            search_name,
            p.get("category").and_then(Value::as_str).unwrap_or(""),
            price_cents,
            p.get("cost_cents").and_then(Value::as_i64),
            p.get("unit").and_then(Value::as_str).unwrap_or("PIEZA"),
            p.get("stock_min_milli")
                .and_then(Value::as_i64)
                .unwrap_or(5000),
            p.get("active").and_then(Value::as_bool).unwrap_or(true) as i64,
            p.get("sat_key").and_then(Value::as_str),
            p.get("sat_unit").and_then(Value::as_str),
            event.hlc,
        ],
    )?;

    if let Some(map) = p.as_object() {
        for (field, val) in map {
            if field != "product_id" {
                apply_single_field(conn, id, field, &event.hlc, val)?;
            }
        }
    }
    Ok(())
}

pub fn apply_product_updated(conn: &Connection, event: &Event) -> Result<()> {
    let product_id = event
        .payload
        .get("product_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta product_id"))?;

    conn.execute(
        "INSERT OR IGNORE INTO products
            (id, barcode, internal_code, name, search_name, category, price_cents,
             cost_cents, unit, stock_min_milli, active, sat_key, sat_unit, updated_hlc)
         VALUES (?1, '', NULL, '', '', '', 0, NULL, 'PIEZA', 5000, 1, NULL, NULL, ?2)",
        params![product_id, event.hlc],
    )?;

    let Some(fields) = event.payload.get("fields").and_then(Value::as_object) else {
        return Ok(());
    };

    for (field, val) in fields {
        apply_single_field(conn, product_id, field, &event.hlc, val)?;
    }
    Ok(())
}

fn apply_single_field(
    conn: &Connection,
    id: &str,
    field: &str,
    hlc: &str,
    val: &Value,
) -> Result<()> {
    match field {
        "barcode" => {
            if let Some(v) = val.as_str() {
                apply_field_lww(conn, id, "barcode", hlc, v, "barcode")?;
            }
        }
        "internal_code" => {
            apply_field_lww(
                conn,
                id,
                "internal_code",
                hlc,
                val.as_str(),
                "internal_code",
            )?;
        }
        "name" => {
            if let Some(v) = val.as_str() {
                apply_field_lww(conn, id, "name", hlc, v, "name")?;
            }
        }
        "search_name" => {
            if let Some(v) = val.as_str() {
                apply_field_lww(conn, id, "search_name", hlc, v, "search_name")?;
            }
        }
        "category" => {
            if let Some(v) = val.as_str() {
                apply_field_lww(conn, id, "category", hlc, v, "category")?;
            }
        }
        "unit" => {
            if let Some(v) = val.as_str() {
                apply_field_lww(conn, id, "unit", hlc, v, "unit")?;
            }
        }
        "price_cents" => {
            if let Some(v) = val.as_i64() {
                apply_field_lww(conn, id, "price_cents", hlc, v, "price_cents")?;
            }
        }
        "cost_cents" => {
            apply_field_lww(conn, id, "cost_cents", hlc, val.as_i64(), "cost_cents")?;
        }
        "stock_min_milli" => {
            apply_field_lww(
                conn,
                id,
                "stock_min_milli",
                hlc,
                val.as_i64(),
                "stock_min_milli",
            )?;
        }
        "active" => {
            if let Some(v) = val.as_bool() {
                apply_field_lww(conn, id, "active", hlc, v as i64, "active")?;
            }
        }
        "sat_key" => {
            apply_field_lww(conn, id, "sat_key", hlc, val.as_str(), "sat_key")?;
        }
        "sat_unit" => {
            apply_field_lww(conn, id, "sat_unit", hlc, val.as_str(), "sat_unit")?;
        }
        _ => {}
    }
    Ok(())
}

pub fn apply_legacy_product_upsert(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload["product"];
    let id = p
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta el campo de texto 'id'"))?;
    let barcode = p.get("barcode").and_then(Value::as_str).unwrap_or("");
    let name = p.get("name").and_then(Value::as_str).unwrap_or("");
    let search_name = p.get("search_name").and_then(Value::as_str).unwrap_or("");
    let price_cents = p.get("price_cents").and_then(Value::as_i64).unwrap_or(0);

    conn.execute(
        "INSERT OR IGNORE INTO products
            (id, barcode, internal_code, name, search_name, category, price_cents,
             cost_cents, unit, stock_min_milli, active, updated_hlc)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            id,
            barcode,
            p.get("internal_code").and_then(Value::as_str),
            name,
            search_name,
            p.get("category").and_then(Value::as_str).unwrap_or(""),
            price_cents,
            p.get("cost_cents").and_then(Value::as_i64),
            p.get("unit").and_then(Value::as_str).unwrap_or("PIEZA"),
            p.get("stock_min_milli")
                .and_then(Value::as_i64)
                .unwrap_or(5000),
            p.get("active").and_then(Value::as_bool).unwrap_or(true) as i64,
            event.hlc,
        ],
    )?;

    if let Some(map) = p.as_object() {
        for (field, val) in map {
            if field != "id" && field != "product_id" {
                apply_single_field(conn, id, field, &event.hlc, val)?;
            }
        }
    }

    if let Some(barcodes) = event.payload.get("barcodes").and_then(Value::as_array) {
        for b in barcodes {
            let Some(code) = b.get("barcode").and_then(Value::as_str) else {
                continue;
            };
            if !code.is_empty() {
                let label = b.get("label").and_then(Value::as_str).unwrap_or("");
                conn.execute(
                    "INSERT OR IGNORE INTO product_barcodes (product_id, barcode, label) VALUES (?1, ?2, ?3)",
                    params![id, code, label],
                )?;
            }
        }
    }
    Ok(())
}

pub fn apply_barcode_added(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let prod_id = p.get("product_id").and_then(Value::as_str).unwrap_or("");
    let barcode = p.get("barcode").and_then(Value::as_str).unwrap_or("");
    let label = p.get("label").and_then(Value::as_str).unwrap_or("");
    if !prod_id.is_empty() && !barcode.is_empty() {
        let was_removed: bool = conn
            .query_row(
                "SELECT 1 FROM barcode_removals WHERE product_id = ?1 AND barcode = ?2 AND hlc >= ?3",
                params![prod_id, barcode, event.hlc],
                |_| Ok(true),
            )
            .optional()?
            .unwrap_or(false);

        let conflict_resolved_other: bool = conn
            .query_row(
                "SELECT 1 FROM code_conflict_resolutions WHERE barcode = ?1 AND chosen_product_id != ?2 AND hlc >= ?3",
                params![barcode, prod_id, event.hlc],
                |_| Ok(true),
            )
            .optional()?
            .unwrap_or(false);

        if !was_removed && !conflict_resolved_other {
            conn.execute(
                "INSERT OR IGNORE INTO product_barcodes (product_id, barcode, label) VALUES (?1, ?2, ?3)",
                params![prod_id, barcode, label],
            )?;
        }
    }
    Ok(())
}

pub fn apply_barcode_removed(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let prod_id = p.get("product_id").and_then(Value::as_str).unwrap_or("");
    let barcode = p.get("barcode").and_then(Value::as_str).unwrap_or("");
    if !prod_id.is_empty() && !barcode.is_empty() {
        conn.execute(
            "INSERT INTO barcode_removals (product_id, barcode, hlc, created_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(product_id, barcode) DO UPDATE SET
                 hlc = excluded.hlc,
                 created_at = excluded.created_at
             WHERE excluded.hlc > barcode_removals.hlc",
            params![prod_id, barcode, event.hlc, event.created_at],
        )?;

        conn.execute(
            "DELETE FROM product_barcodes WHERE product_id = ?1 AND barcode = ?2",
            params![prod_id, barcode],
        )?;
    }
    Ok(())
}

pub fn apply_code_conflict_resolved(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let conflict_id = p
        .get("conflict_id")
        .and_then(Value::as_str)
        .unwrap_or(&event.id);
    let barcode = p.get("barcode").and_then(Value::as_str).unwrap_or("");
    let chosen_id = p
        .get("chosen_product_id")
        .and_then(Value::as_str)
        .unwrap_or("");

    if !barcode.is_empty() && !chosen_id.is_empty() {
        conn.execute(
            "INSERT INTO code_conflict_resolutions (conflict_id, barcode, chosen_product_id, hlc, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(conflict_id) DO UPDATE SET
                 barcode = excluded.barcode,
                 chosen_product_id = excluded.chosen_product_id,
                 hlc = excluded.hlc,
                 created_at = excluded.created_at
             WHERE excluded.hlc > code_conflict_resolutions.hlc",
            params![conflict_id, barcode, chosen_id, event.hlc, event.created_at],
        )?;

        // Quitar el código de barras alterno de todos los demás productos
        conn.execute(
            "DELETE FROM product_barcodes WHERE product_id != ?1 AND barcode = ?2",
            params![chosen_id, barcode],
        )?;

        // Si otro producto lo tenía como código principal, sustituirlo por su internal_code usando LWW
        let other_products: Vec<(String, Option<String>)> = {
            let mut stmt = conn.prepare(
                "SELECT id, internal_code FROM products WHERE id != ?1 AND barcode = ?2",
            )?;
            let rows = stmt.query_map(params![chosen_id, barcode], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        for (other_id, ic) in other_products {
            let new_barcode = ic.unwrap_or_default();
            apply_field_lww(
                conn,
                &other_id,
                "barcode",
                &event.hlc,
                new_barcode.as_str(),
                "barcode",
            )?;
        }
    }
    Ok(())
}

pub fn apply_unit_created(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let unit_id = p.get("unit_id").and_then(Value::as_str).unwrap_or("");
    let name = p.get("name").and_then(Value::as_str).unwrap_or(unit_id);
    let symbol = p.get("symbol").and_then(Value::as_str).unwrap_or(unit_id);
    let allow_fractional = p
        .get("allow_fractional")
        .and_then(Value::as_bool)
        .unwrap_or(false) as i64;

    if !unit_id.is_empty() {
        conn.execute(
            "INSERT OR IGNORE INTO units (id, name, symbol, allow_fractional) VALUES (?1, ?2, ?3, ?4)",
            params![unit_id.to_uppercase(), name, symbol.to_uppercase(), allow_fractional],
        )?;
    }
    Ok(())
}
