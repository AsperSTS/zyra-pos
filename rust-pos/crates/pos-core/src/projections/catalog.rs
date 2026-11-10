//! Proyección del catálogo de productos y códigos de barras.
//!
//! Maneja resolución LWW (Last-Write-Wins) a nivel de campo mediante `product_fields_hlc`.

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::model::Event;

fn resolve_barcode_fallback(
    conn: &Connection,
    product_id: &str,
    hlc: &str,
    code_str: &str,
) -> Result<Option<String>> {
    if code_str.is_empty() {
        return Ok(None);
    }
    let overridden: bool = conn
        .query_row(
            "SELECT 1 FROM code_conflict_resolutions
             WHERE barcode = ?1 AND chosen_product_id != ?2 AND hlc >= ?3
             LIMIT 1",
            params![code_str, product_id, hlc],
            |_| Ok(true),
        )
        .optional()?
        .unwrap_or(false);
    if !overridden {
        return Ok(None);
    }
    let fallback: String = conn
        .query_row(
            "SELECT COALESCE(internal_code, '') FROM products WHERE id = ?1",
            params![product_id],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or_default();
    Ok(Some(fallback))
}

pub fn apply_field_lww<T: rusqlite::ToSql>(
    conn: &Connection,
    product_id: &str,
    field_name: &str,
    hlc: &str,
    value: T,
    column_name: &str,
) -> Result<bool> {
    conn.execute(
        "INSERT OR IGNORE INTO products
            (id, barcode, internal_code, name, search_name, category, price_cents,
             cost_cents, unit, stock_min_milli, active, sat_key, sat_unit, updated_hlc)
         VALUES (?1, '', NULL, '', '', '', 0, NULL, 'PIEZA', 5000, 1, NULL, NULL, ?2)",
        params![product_id, hlc],
    )?;
    let affected = conn.execute(
        "INSERT INTO product_fields_hlc (product_id, field_name, hlc)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(product_id, field_name) DO UPDATE SET
             hlc = excluded.hlc
         WHERE excluded.hlc > product_fields_hlc.hlc",
        params![product_id, field_name, hlc],
    )?;
    if affected == 0 {
        return Ok(false);
    }
    if field_name == "barcode" {
        if let rusqlite::types::ToSqlOutput::Borrowed(rusqlite::types::ValueRef::Text(b)) =
            value.to_sql()?
        {
            let code_str = std::str::from_utf8(b).unwrap_or("");
            if let Some(fallback) = resolve_barcode_fallback(conn, product_id, hlc, code_str)? {
                conn.execute(
                    "UPDATE products SET barcode = ?1, updated_hlc = CASE WHEN ?2 > updated_hlc THEN ?2 ELSE updated_hlc END WHERE id = ?3",
                    params![fallback, hlc, product_id],
                )?;
                return Ok(true);
            }
        }
    }
    let sql = format!(
        "UPDATE products SET {column_name} = ?1, updated_hlc = CASE WHEN ?2 > updated_hlc THEN ?2 ELSE updated_hlc END WHERE id = ?3"
    );
    conn.execute(&sql, params![value, hlc, product_id])?;
    Ok(true)
}

pub fn apply_product_created(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let id = p
        .get("product_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta product_id"))?;
    let name = p.get("name").and_then(Value::as_str).unwrap_or("");
    let search_name = p.get("search_name").and_then(Value::as_str).unwrap_or("");
    let price_cents = p.get("price_cents").and_then(Value::as_i64).unwrap_or(0);

    conn.execute(
        "INSERT OR IGNORE INTO products
            (id, barcode, internal_code, name, search_name, category, price_cents,
             cost_cents, unit, stock_min_milli, active, sat_key, sat_unit, updated_hlc)
         VALUES (?1, '', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            id,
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

    if let Some(ic) = p.get("internal_code") {
        apply_single_field(conn, id, "internal_code", &event.hlc, ic)?;
    }
    if let Some(map) = p.as_object() {
        for (field, val) in map {
            if field != "product_id" && field != "internal_code" {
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
        "barcode" | "name" | "search_name" | "category" | "unit" => {
            if let Some(v) = val.as_str() {
                apply_field_lww(conn, id, field, hlc, v, field)?;
            }
        }
        "internal_code" | "sat_key" | "sat_unit" => {
            apply_field_lww(conn, id, field, hlc, val.as_str(), field)?;
        }
        "price_cents" => {
            if let Some(v) = val.as_i64() {
                apply_field_lww(conn, id, "price_cents", hlc, v, "price_cents")?;
            }
        }
        "cost_cents" | "stock_min_milli" => {
            apply_field_lww(conn, id, field, hlc, val.as_i64(), field)?;
        }
        "active" => {
            if let Some(v) = val.as_bool() {
                apply_field_lww(conn, id, "active", hlc, v as i64, "active")?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Códigos de barras alternos que traía el alta del producto (los vacíos se ignoran).
fn apply_legacy_barcodes(conn: &Connection, event: &Event, product_id: &str) -> Result<()> {
    let Some(barcodes) = event.payload.get("barcodes").and_then(Value::as_array) else {
        return Ok(());
    };
    for b in barcodes {
        let Some(code) = b
            .get("barcode")
            .and_then(Value::as_str)
            .filter(|c| !c.is_empty())
        else {
            continue;
        };
        let label = b.get("label").and_then(Value::as_str).unwrap_or("");
        let payload =
            serde_json::json!({"product_id": product_id, "barcode": code, "label": label});
        apply_barcode_added(
            conn,
            &Event {
                payload,
                ..event.clone()
            },
        )?;
    }
    Ok(())
}

pub fn apply_legacy_product_upsert(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload["product"];
    let id = p
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta el campo de texto 'id'"))?;
    let name = p.get("name").and_then(Value::as_str).unwrap_or("");
    let search_name = p.get("search_name").and_then(Value::as_str).unwrap_or("");
    let price_cents = p.get("price_cents").and_then(Value::as_i64).unwrap_or(0);

    conn.execute(
        "INSERT OR IGNORE INTO products
            (id, barcode, internal_code, name, search_name, category, price_cents,
             cost_cents, unit, stock_min_milli, active, updated_hlc)
         VALUES (?1, '', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            id,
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

    if let Some(ic) = p.get("internal_code") {
        apply_single_field(conn, id, "internal_code", &event.hlc, ic)?;
    }
    if let Some(map) = p.as_object() {
        for (field, val) in map {
            if field != "id" && field != "product_id" && field != "internal_code" {
                apply_single_field(conn, id, field, &event.hlc, val)?;
            }
        }
    }

    apply_legacy_barcodes(conn, event, id)?;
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
    let cid = p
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
                 barcode = excluded.barcode, chosen_product_id = excluded.chosen_product_id,
                 hlc = excluded.hlc, created_at = excluded.created_at
             WHERE excluded.hlc > code_conflict_resolutions.hlc",
            params![cid, barcode, chosen_id, event.hlc, event.created_at],
        )?;
        conn.execute(
            "DELETE FROM product_barcodes WHERE product_id != ?1 AND barcode = ?2",
            params![chosen_id, barcode],
        )?;
        conn.execute(
            "UPDATE products
             SET barcode = COALESCE(internal_code, '')
             WHERE id != ?1
               AND barcode = ?2
               AND COALESCE((SELECT hlc FROM product_fields_hlc WHERE product_id = products.id AND field_name = 'barcode'), '') <= ?3",
            params![chosen_id, barcode, event.hlc],
        )?;
    }
    Ok(())
}

pub fn apply_unit_created(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let unit_id = p.get("unit_id").and_then(Value::as_str).unwrap_or("");
    if !unit_id.is_empty() {
        let name = p.get("name").and_then(Value::as_str).unwrap_or(unit_id);
        let symbol = p.get("symbol").and_then(Value::as_str).unwrap_or(unit_id);
        let frac = p
            .get("allow_fractional")
            .and_then(Value::as_bool)
            .unwrap_or(false) as i64;
        conn.execute(
            "INSERT OR IGNORE INTO units (id, name, symbol, allow_fractional) VALUES (?1, ?2, ?3, ?4)",
            params![unit_id.to_uppercase(), name, symbol.to_uppercase(), frac],
        )?;
    }
    Ok(())
}
