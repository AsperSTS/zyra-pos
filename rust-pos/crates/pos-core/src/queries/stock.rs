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

pub fn get_price_info(conn: &Connection, product_id: &str) -> Result<Value> {
    let mut base_stmt = conn.prepare("SELECT price_cents FROM products WHERE id = ?1")?;
    let mut base_rows = base_stmt.query_map(params![product_id], |r| r.get::<_, i64>(0))?;
    let base_price = match base_rows.next() {
        Some(p) => p?,
        None => return Err(Error::msg("Producto no encontrado")),
    };

    let mut sched_stmt = conn.prepare(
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
    let schedules = sched_stmt.query_map(params![product_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, i64>(4)?,
            r.get::<_, String>(5)?,
        ))
    })?;

    let mut current_price = base_price;
    let mut has_pending = false;
    let mut next_price = None;
    let mut next_stock = None;

    for s in schedules {
        let (_sid, scheduled_price, threshold, mode, created_at, sched_hlc) = s?;
        if mode == "NEW_ONLY" {
            // R13: Verificar si hubo cambio de precio posterior usando HLC
            let later_change: bool = conn.query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM price_changes pc
                    LEFT JOIN events e ON e.id = pc.id
                    WHERE pc.product_id = ?1
                      AND (
                          (e.hlc IS NOT NULL AND e.hlc != '' AND ?2 != '' AND e.hlc > ?2)
                          OR pc.created_at > ?3
                      )
                )",
                params![product_id, sched_hlc, created_at],
                |r| r.get(0),
            )?;
            if later_change {
                continue;
            }

            // R13: el precio nuevo entra cuando el stock acumulado baja a stock_before (threshold) o menos
            // Filtrar y ordenar stock_moves por hlc > schedule.hlc
            let stock_at_sched: i64 = conn.query_row(
                "SELECT COALESCE(SUM(sm.delta_milli), 0)
                 FROM stock_moves sm
                 LEFT JOIN events e ON e.id = sm.id
                 WHERE sm.product_id = ?1
                   AND (
                       (e.hlc IS NOT NULL AND e.hlc != '' AND ?2 != '' AND e.hlc <= ?2)
                       OR sm.created_at <= ?3
                   )",
                params![product_id, sched_hlc, created_at],
                |r| r.get(0),
            )?;

            let mut running = stock_at_sched;
            let mut activated = running <= threshold;

            if !activated {
                let mut moves_stmt = conn.prepare(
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
                let moves = moves_stmt
                    .query_map(params![product_id, sched_hlc, created_at], |r| {
                        r.get::<_, i64>(0)
                    })?;
                for m in moves {
                    running += m?;
                    if running <= threshold {
                        activated = true;
                        break;
                    }
                }
            }

            if activated {
                current_price = scheduled_price;
            } else {
                has_pending = true;
                next_price = Some(scheduled_price);
                next_stock = Some(threshold);
            }
        }
    }

    Ok(json!({
        "current_price_cents": current_price,
        "has_pending_price": has_pending,
        "next_price_cents": next_price,
        "next_price_at_stock_milli": next_stock,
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
        ORDER BY p.name COLLATE NOCASE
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
