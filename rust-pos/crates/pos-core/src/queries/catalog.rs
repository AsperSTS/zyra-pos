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
    COALESCE((SELECT SUM(m.delta_milli) FROM stock_moves m WHERE m.product_id = p.id), 0) AS stock_calc,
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

/// Filtro de la lista de inventario. Se aplica en SQL para que cubra todo el catálogo,
/// no solo la página cargada en pantalla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StockFilter {
    /// Activos; con `include_inactive` también los dados de baja.
    All,
    /// Activos con stock por debajo del mínimo (incluye sobregiro).
    Low,
    /// Activos con stock negativo (R7).
    Oversold,
    /// Solo los dados de baja.
    Inactive,
}

impl StockFilter {
    pub fn parse(value: Option<&str>) -> Self {
        match value.unwrap_or_default() {
            "bajo" => Self::Low,
            "sobregiro" => Self::Oversold,
            "inactivos" => Self::Inactive,
            _ => Self::All,
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::All => "",
            Self::Low => "bajo",
            Self::Oversold => "sobregiro",
            Self::Inactive => "inactivos",
        }
    }
}

pub fn list_products_cursor(
    conn: &Connection,
    query: &str,
    include_inactive: bool,
    limit: i64,
    cursor_name: Option<&str>,
    cursor_id: Option<&str>,
) -> Result<Vec<Value>> {
    let cursor = cursor_name.zip(cursor_id);
    list_products_filtered(
        conn,
        query,
        include_inactive,
        StockFilter::All,
        limit,
        cursor,
    )
}

pub fn list_products_filtered(
    conn: &Connection,
    query: &str,
    include_inactive: bool,
    filter: StockFilter,
    limit: i64,
    cursor: Option<(&str, &str)>,
) -> Result<Vec<Value>> {
    let needle = normalize(query);
    let like = format!("%{needle}%");
    let (c_name, c_id) = cursor.unwrap_or_default();

    // SQLite permite usar el alias `stock_calc` de PRODUCT_COLUMNS en el WHERE.
    let sql = format!(
        "SELECT {PRODUCT_COLUMNS}
         FROM products p
         WHERE (CASE ?8
                  WHEN 'inactivos' THEN p.active = 0
                  WHEN '' THEN (?1 = 1 OR p.active = 1)
                  ELSE p.active = 1 END)
           AND (?8 != 'bajo' OR stock_calc < p.stock_min_milli)
           AND (?8 != 'sobregiro' OR stock_calc < 0)
           AND (?2 = '' OR p.search_name LIKE ?3 OR p.barcode LIKE ?3 OR p.internal_code LIKE ?3
                OR p.category LIKE ?3)
           AND (?5 = 0 OR (p.name COLLATE ES > ?6 OR (p.name COLLATE ES = ?6 AND p.id > ?7)))
         ORDER BY p.name COLLATE ES, p.id
         LIMIT ?4"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(
        params![
            include_inactive as i64,
            needle,
            like,
            limit,
            cursor.is_some() as i64,
            c_name,
            c_id,
            filter.code(),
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
         ORDER BY p.name COLLATE ES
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
    // B7: los códigos se guardan sin espacios ni guiones y en mayúsculas; se busca igual.
    let norm = crate::text::normalize_barcode(code);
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
         ORDER BY p.name COLLATE ES"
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

/// Totales de inventario de todo el catálogo activo: número de productos, valor a costo
/// (costo × stock, en centavos, R1/R2) y cuántos están bajo mínimo o en sobregiro.
pub fn inventory_summary(conn: &Connection) -> Result<Value> {
    let sql = "
        WITH s AS (
            SELECT p.cost_cents, p.stock_min_milli,
                   COALESCE((SELECT SUM(m.delta_milli) FROM stock_moves m
                             WHERE m.product_id = p.id), 0) AS stock
            FROM products p WHERE p.active = 1
        )
        SELECT COUNT(*),
               COALESCE(SUM(CASE WHEN stock > 0 THEN COALESCE(cost_cents, 0) * stock ELSE 0 END), 0),
               COALESCE(SUM(stock < stock_min_milli), 0),
               COALESCE(SUM(stock < 0), 0)
        FROM s";
    let (count, value_milli_cents, low, oversold) = conn.query_row(sql, [], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, i64>(3)?,
        ))
    })?;
    // Redondeo a la mitad hacia arriba de milésimas a centavos.
    let value_cents = (value_milli_cents + 500) / 1000;
    Ok(json!({
        "count": count,
        "value_cents": value_cents,
        "low": low,
        "oversold": oversold,
    }))
}
