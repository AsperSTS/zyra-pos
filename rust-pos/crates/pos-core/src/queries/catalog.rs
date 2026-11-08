//! Consultas de lectura para el catálogo de productos.

use std::collections::HashSet;

use rusqlite::{params, Connection, Row};
use serde_json::{json, Value};

use crate::error::Result;
use crate::normalize;

fn product_row(row: &Row<'_>) -> rusqlite::Result<Value> {
    let barcodes: String = row.get(11)?;
    let stock_milli: i64 = row.get(9)?;
    let reserved_milli: i64 = row.get(12)?;
    let available_milli = stock_milli - reserved_milli;
    Ok(json!({
        "id": row.get::<_, String>(0)?,
        "barcode": row.get::<_, String>(1)?,
        "internal_code": row.get::<_, Option<String>>(2)?,
        "name": row.get::<_, String>(3)?,
        "category": row.get::<_, String>(4)?,
        "price_cents": row.get::<_, i64>(5)?,
        "cost_cents": row.get::<_, Option<i64>>(6)?,
        "unit": row.get::<_, String>(7)?,
        "stock_min_milli": row.get::<_, i64>(8)?,
        "stock_milli": stock_milli,
        "reserved_milli": reserved_milli,
        "available_milli": available_milli,
        "active": row.get::<_, i64>(10)? != 0,
        "barcodes": serde_json::from_str::<Value>(&barcodes).unwrap_or_else(|_| json!([])),
        "has_pending_price": false,
        "next_price_cents": serde_json::Value::Null,
        "next_price_at_stock_milli": serde_json::Value::Null,
    }))
}

const PRODUCT_COLUMNS: &str = "
    p.id, p.barcode, p.internal_code, p.name, p.category, p.price_cents, p.cost_cents,
    p.unit, p.stock_min_milli,
    COALESCE((SELECT SUM(m.delta_milli) FROM stock_moves m WHERE m.product_id = p.id), 0),
    p.active,
    COALESCE((SELECT json_group_array(json_object('barcode', pb.barcode, 'label', pb.label))
              FROM product_barcodes pb WHERE pb.product_id = p.id), '[]'),
    COALESCE((SELECT SUM(i.qty_milli) FROM order_items i JOIN orders o ON o.id = i.order_id
              WHERE i.product_id = p.id AND o.kind = 'layaway'
                AND NOT EXISTS (SELECT 1 FROM order_deliveries od WHERE od.order_id = o.id)
                AND NOT EXISTS (SELECT 1 FROM order_cancellations oc WHERE oc.order_id = o.id)), 0)
";

fn active_scheduled_products(conn: &Connection) -> Result<HashSet<String>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT ps.product_id
         FROM price_schedules ps
         WHERE ps.cancelled = 0
           AND NOT EXISTS (
               SELECT 1 FROM price_schedule_cancellations psc
               WHERE (psc.schedule_id != '' AND psc.schedule_id = ps.schedule_id)
                  OR (psc.product_id != '' AND psc.product_id = ps.product_id)
           )",
    )?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    let mut set = HashSet::new();
    for r in rows {
        set.insert(r?);
    }
    Ok(set)
}

pub fn list_products_cursor(
    conn: &Connection,
    query: &str,
    include_inactive: bool,
    limit: i64,
    cursor_name: Option<&str>,
    cursor_id: Option<&str>,
) -> Result<Vec<Value>> {
    let needle = normalize(query);
    let like = format!("%{needle}%");
    let has_cursor = cursor_name.is_some() && cursor_id.is_some();
    let c_name = cursor_name.unwrap_or_default();
    let c_id = cursor_id.unwrap_or_default();

    let sql = format!(
        "SELECT {PRODUCT_COLUMNS}
         FROM products p
         WHERE (?1 = 0 OR p.active = 1)
           AND (?2 = '' OR p.search_name LIKE ?3 OR p.barcode LIKE ?3 OR p.internal_code LIKE ?3)
           AND (?5 = 0 OR (p.name COLLATE NOCASE > ?6 OR (p.name COLLATE NOCASE = ?6 AND p.id > ?7)))
         ORDER BY p.name COLLATE NOCASE, p.id
         LIMIT ?4"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(
        params![
            include_inactive as i64,
            needle,
            like,
            limit,
            has_cursor as i64,
            c_name,
            c_id
        ],
        product_row,
    )?;
    let scheduled = active_scheduled_products(conn)?;
    let mut out = Vec::new();
    for row in rows {
        let mut p = row?;
        if let Some(id) = p.get("id").and_then(Value::as_str) {
            if scheduled.contains(id) {
                p = enrich_price_info(conn, p);
            }
        }
        out.push(p);
    }
    Ok(out)
}

pub fn list_products(
    conn: &Connection,
    query: &str,
    include_inactive: bool,
    limit: i64,
) -> Result<Vec<Value>> {
    list_products_cursor(conn, query, include_inactive, limit, None, None)
}

fn enrich_price_info(conn: &Connection, mut prod: Value) -> Value {
    if let Some(id) = prod.get("id").and_then(Value::as_str) {
        if let Ok(info) = crate::queries::stock::get_price_info(conn, id) {
            prod["price_cents"] = info["current_price_cents"].clone();
            prod["has_pending_price"] = info["has_pending_price"].clone();
            prod["next_price_cents"] = info["next_price_cents"].clone();
            prod["next_price_at_stock_milli"] = info["next_price_at_stock_milli"].clone();
        }
    }
    prod
}

pub fn find_product(conn: &Connection, code: &str) -> Result<Option<Value>> {
    let sql = format!(
        "SELECT {PRODUCT_COLUMNS}
         FROM products p
         WHERE p.active = 1
           AND (p.barcode = ?1 OR p.internal_code = ?1
                OR EXISTS (SELECT 1 FROM product_barcodes pb
                           WHERE pb.product_id = p.id AND pb.barcode = ?1))
         ORDER BY p.name COLLATE NOCASE
         LIMIT 1"
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query_map(params![code.trim()], product_row)?;
    match rows.next() {
        Some(row) => {
            let mut p = row?;
            if let Some(id) = p.get("id").and_then(Value::as_str) {
                let scheduled = active_scheduled_products(conn)?;
                if scheduled.contains(id) {
                    p = enrich_price_info(conn, p);
                }
            }
            Ok(Some(p))
        }
        None => Ok(None),
    }
}

pub fn get_product(conn: &Connection, id: &str) -> Result<Option<Value>> {
    let sql = format!("SELECT {PRODUCT_COLUMNS} FROM products p WHERE p.id = ?1");
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query_map(params![id], product_row)?;
    match rows.next() {
        Some(row) => {
            let mut p = row?;
            let scheduled = active_scheduled_products(conn)?;
            if scheduled.contains(id) {
                p = enrich_price_info(conn, p);
            }
            Ok(Some(p))
        }
        None => Ok(None),
    }
}

pub fn matches_by_code(conn: &Connection, code: &str) -> Result<Vec<Value>> {
    let norm = code.trim();
    if norm.is_empty() {
        return Ok(Vec::new());
    }
    let sql = format!(
        "SELECT {PRODUCT_COLUMNS}
         FROM products p
         WHERE p.active = 1
           AND (p.barcode = ?1 OR p.internal_code = ?1
                OR EXISTS (SELECT 1 FROM product_barcodes pb
                           WHERE pb.product_id = p.id AND pb.barcode = ?1))
         ORDER BY p.name COLLATE NOCASE"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![norm], product_row)?;
    let scheduled = active_scheduled_products(conn)?;
    let mut out = Vec::new();
    for row in rows {
        let mut p = row?;
        if let Some(id) = p.get("id").and_then(Value::as_str) {
            if scheduled.contains(id) {
                p = enrich_price_info(conn, p);
            }
        }
        out.push(p);
    }
    Ok(out)
}

pub fn list_code_conflicts(conn: &Connection) -> Result<Vec<Value>> {
    let mut stmt = conn
        .prepare("SELECT barcode, product_count FROM code_conflicts ORDER BY product_count DESC")?;
    let rows = stmt.query_map([], |r| {
        Ok(json!({
            "barcode": r.get::<_, String>(0)?,
            "product_count": r.get::<_, i64>(1)?,
        }))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}
