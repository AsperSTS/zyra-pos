//! Consultas de inventario y cálculo de precio vigente (R13, R14, R16).

use rusqlite::{params, Connection};
use serde_json::{json, Value};

use crate::error::{Error, Result};

pub fn get_current_stock(conn: &Connection, product_id: &str) -> Result<i64> {
    let stock: i64 = conn.query_row(
        "SELECT COALESCE(SUM(delta_milli), 0) FROM stock_moves WHERE product_id = ?1",
        params![product_id],
        |r| r.get(0),
    )?;
    Ok(stock)
}

/// R68: Disponible = stock - SUM(piezas apartadas en pedidos no entregados ni cancelados).
pub fn get_available_stock(conn: &Connection, product_id: &str) -> Result<i64> {
    let stock = get_current_stock(conn, product_id)?;
    let reserved: i64 = conn.query_row(
        "SELECT COALESCE(SUM(i.qty_milli), 0)
         FROM order_items i
         JOIN orders o ON o.id = i.order_id
         WHERE i.product_id = ?1
           AND o.kind = 'layaway'
           AND NOT EXISTS (SELECT 1 FROM order_deliveries od WHERE od.order_id = o.id)
           AND NOT EXISTS (SELECT 1 FROM order_cancellations oc WHERE oc.order_id = o.id)",
        params![product_id],
        |r| r.get(0),
    )?;
    Ok(stock - reserved)
}

/// Cambio de precio programado para un producto (R13, R16).
struct Schedule {
    price_cents: i64,
    /// Stock (milésimas) a partir del cual entra el precio nuevo.
    threshold_milli: i64,
    mode: String,
    created_at: i64,
    hlc: String,
}

fn base_price_of(conn: &Connection, product_id: &str) -> Result<i64> {
    let mut stmt = conn.prepare("SELECT price_cents FROM products WHERE id = ?1")?;
    let mut rows = stmt.query_map(params![product_id], |r| r.get::<_, i64>(0))?;
    match rows.next() {
        Some(price) => Ok(price?),
        None => Err(Error::msg("Producto no encontrado")),
    }
}

/// Programaciones vigentes del producto (no canceladas), de la más vieja a la más nueva.
fn pending_schedules(conn: &Connection, product_id: &str) -> Result<Vec<Schedule>> {
    let mut stmt = conn.prepare(
        "SELECT ps.schedule_id, ps.scheduled_price_cents, ps.effective_at, ps.apply_mode, ps.created_at,
                COALESCE(e.hlc, '')
         FROM price_schedules ps
         LEFT JOIN events e ON e.id = ps.schedule_id
         WHERE ps.product_id = ?1
           AND ps.cancelled = 0
           AND NOT EXISTS (
               SELECT 1 FROM price_schedule_cancellations psc
               WHERE (psc.schedule_id != '' AND psc.schedule_id = ps.schedule_id)
                  OR (psc.product_id != '' AND psc.product_id = ps.product_id)
           )
         ORDER BY COALESCE(e.hlc, printf('%020d', ps.created_at)) ASC",
    )?;
    let rows = stmt.query_map(params![product_id], |r| {
        Ok(Schedule {
            price_cents: r.get(1)?,
            threshold_milli: r.get(2)?,
            mode: r.get(3)?,
            created_at: r.get(4)?,
            hlc: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// R13: ¿hubo un cambio de precio posterior a la programación? (por HLC o, sin él, por fecha).
fn has_later_price_change(conn: &Connection, product_id: &str, s: &Schedule) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM price_changes pc
            LEFT JOIN events e ON e.id = pc.id
            WHERE pc.product_id = ?1
              AND (
                  (e.hlc IS NOT NULL AND e.hlc != '' AND ?2 != '' AND e.hlc > ?2)
                  OR pc.created_at > ?3
              )
        )",
        params![product_id, s.hlc, s.created_at],
        |r| r.get(0),
    )?)
}

/// R13: el precio nuevo entra cuando el stock acumulado, contando los movimientos desde la
/// programación, baja a `threshold_milli` o menos.
fn stock_reaches_threshold(conn: &Connection, product_id: &str, s: &Schedule) -> Result<bool> {
    let at_schedule: i64 = conn.query_row(
        "SELECT COALESCE(SUM(sm.delta_milli), 0)
         FROM stock_moves sm
         LEFT JOIN events e ON e.id = sm.id
         WHERE sm.product_id = ?1
           AND (
               (e.hlc IS NOT NULL AND e.hlc != '' AND ?2 != '' AND e.hlc <= ?2)
               OR sm.created_at <= ?3
           )",
        params![product_id, s.hlc, s.created_at],
        |r| r.get(0),
    )?;
    let mut running = at_schedule;
    if running <= s.threshold_milli {
        return Ok(true);
    }
    let mut stmt = conn.prepare(
        "SELECT sm.delta_milli
         FROM stock_moves sm
         LEFT JOIN events e ON e.id = sm.id
         WHERE sm.product_id = ?1
           AND (
               (e.hlc IS NOT NULL AND e.hlc != '' AND ?2 != '' AND e.hlc > ?2)
               OR sm.created_at > ?3
           )
         ORDER BY COALESCE(e.hlc, printf('%020d', sm.created_at)) ASC",
    )?;
    let moves = stmt.query_map(params![product_id, s.hlc, s.created_at], |r| {
        r.get::<_, i64>(0)
    })?;
    for delta in moves {
        running += delta?;
        if running <= s.threshold_milli {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Precio vigente de un producto y, si lo hay, el precio programado que aún espera su stock.
pub fn get_price_info(conn: &Connection, product_id: &str) -> Result<Value> {
    let mut current_price = base_price_of(conn, product_id)?;
    let mut next: Option<(i64, i64)> = None;

    for s in pending_schedules(conn, product_id)? {
        if s.mode != "NEW_ONLY" || has_later_price_change(conn, product_id, &s)? {
            continue;
        }
        if stock_reaches_threshold(conn, product_id, &s)? {
            current_price = s.price_cents;
        } else {
            next = Some((s.price_cents, s.threshold_milli));
        }
    }

    Ok(json!({
        "current_price_cents": current_price,
        "has_pending_price": next.is_some(),
        "next_price_cents": next.map(|(price, _)| price),
        "next_price_at_stock_milli": next.map(|(_, stock)| stock),
    }))
}

pub fn get_effective_price(
    conn: &Connection,
    product_id: &str,
    customer_id: Option<&str>,
) -> Result<i64> {
    if let Some(cid) = customer_id {
        if let Some(sp) =
            crate::queries::promotions::get_customer_special_price(conn, cid, product_id)?
        {
            return Ok(sp.special_price_cents);
        }
    }
    let info = get_price_info(conn, product_id)?;
    Ok(info["current_price_cents"].as_i64().unwrap_or(0))
}

pub fn list_stock_moves(
    conn: &Connection,
    product_id: Option<&str>,
    limit: i64,
) -> Result<Vec<Value>> {
    let sql = "
        SELECT sm.id, sm.product_id, p.name, sm.delta_milli, sm.reason, sm.ref_id, sm.note, sm.created_at, sm.device_id
        FROM stock_moves sm
        LEFT JOIN products p ON p.id = sm.product_id
        WHERE (?1 IS NULL OR sm.product_id = ?1)
        ORDER BY sm.created_at DESC, sm.rowid DESC
        LIMIT ?2
    ";
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params![product_id, limit], |r| {
        Ok(json!({
            "id": r.get::<_, String>(0)?,
            "product_id": r.get::<_, String>(1)?,
            "product_name": r.get::<_, Option<String>>(2)?.unwrap_or_else(|| "—".into()),
            "delta_milli": r.get::<_, i64>(3)?,
            "reason": r.get::<_, String>(4)?,
            "ref_id": r.get::<_, Option<String>>(5)?,
            "note": r.get::<_, String>(6)?,
            "created_at": r.get::<_, i64>(7)?,
            "device_id": r.get::<_, String>(8)?,
        }))
    })?;

    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn list_price_changes(
    conn: &Connection,
    product_id: Option<&str>,
    limit: i64,
) -> Result<Vec<Value>> {
    let sql = "
        SELECT pc.id, pc.product_id, p.name, pc.price_cents, pc.old_price_cents, pc.strategy, pc.reason, pc.created_at, pc.device_id
        FROM price_changes pc
        LEFT JOIN products p ON p.id = pc.product_id
        WHERE (?1 IS NULL OR pc.product_id = ?1)
        ORDER BY pc.created_at DESC
        LIMIT ?2
    ";
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params![product_id, limit], |r| {
        Ok(json!({
            "id": r.get::<_, String>(0)?,
            "product_id": r.get::<_, String>(1)?,
            "product_name": r.get::<_, Option<String>>(2)?.unwrap_or_else(|| "—".into()),
            "price_cents": r.get::<_, i64>(3)?,
            "old_price_cents": r.get::<_, i64>(4)?,
            "strategy": r.get::<_, String>(5)?,
            "reason": r.get::<_, String>(6)?,
            "created_at": r.get::<_, i64>(7)?,
            "device_id": r.get::<_, String>(8)?,
        }))
    })?;

    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn list_pending_price_schedules(conn: &Connection) -> Result<Vec<Value>> {
    let sql = "
        SELECT ps.schedule_id, ps.product_id, p.name, p.price_cents, ps.scheduled_price_cents, ps.effective_at, ps.apply_mode, ps.reason, ps.created_at
        FROM price_schedules ps
        JOIN products p ON p.id = ps.product_id
        WHERE ps.cancelled = 0
          AND NOT EXISTS (
              SELECT 1 FROM price_schedule_cancellations psc
              WHERE (psc.schedule_id != '' AND psc.schedule_id = ps.schedule_id)
                 OR (psc.product_id != '' AND psc.product_id = ps.product_id)
          )
        ORDER BY p.name COLLATE ES
    ";
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |r| {
        Ok(json!({
            "schedule_id": r.get::<_, String>(0)?,
            "product_id": r.get::<_, String>(1)?,
            "product_name": r.get::<_, String>(2)?,
            "current_price_cents": r.get::<_, i64>(3)?,
            "scheduled_price_cents": r.get::<_, i64>(4)?,
            "threshold_stock_milli": r.get::<_, i64>(5)?,
            "apply_mode": r.get::<_, String>(6)?,
            "reason": r.get::<_, String>(7)?,
            "created_at": r.get::<_, i64>(8)?,
        }))
    })?;

    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn suggest_last_known_cost(conn: &Connection, name: &str) -> Result<Option<i64>> {
    let key = crate::text::search_key(name);
    // 1. Buscar en productos por nombre normalizado (search_key)
    let mut stmt = conn.prepare(
        "SELECT cost_cents FROM products WHERE search_name = ?1 AND cost_cents IS NOT NULL ORDER BY id DESC LIMIT 1",
    )?;
    let mut rows = stmt.query_map(params![key], |r| r.get::<_, i64>(0))?;
    if let Some(r) = rows.next() {
        return Ok(Some(r?));
    }

    // 2. Buscar en líneas de venta pasadas
    let mut stmt_sale = conn.prepare(
        "SELECT unit_cost_cents FROM sale_items WHERE unit_cost_cents IS NOT NULL ORDER BY id DESC",
    )?;
    let mut rows_sale = stmt_sale.query_map([], |r| r.get::<_, i64>(0))?;
    if let Some(r) = rows_sale.next() {
        return Ok(Some(r?));
    }

    Ok(None)
}
