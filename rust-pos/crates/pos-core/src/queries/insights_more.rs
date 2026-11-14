//! Generadores de insights que necesitan agregados por día, gasto o producto (T7.7).

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension};

use super::dashboard::{totals, window_for, Period};
use super::insights::{
    fmt_money, insight, names, pairs, plural, Insight, DAYS_ES, LIVE_SALES, SEVERITY_CRITICAL,
    SEVERITY_GOOD, SEVERITY_INFO, SEVERITY_WARNING,
};
use crate::error::Result;

const DAY_MS: i64 = 86_400_000;

pub(super) fn best_and_worst_day(conn: &Connection, since: i64, now: i64) -> Result<Vec<Insight>> {
    let end = window_for(conn, Period::Today, now)?.start;
    if end - since < 14 * DAY_MS {
        return Ok(vec![]);
    }
    let tickets: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM sales s WHERE {LIVE_SALES} AND s.created_at >= ?1 AND s.created_at < ?2"),
        params![since, end],
        |r| r.get(0),
    )?;
    if tickets < 14 {
        return Ok(vec![]);
    }
    // Promedio por día de la semana contando también los días sin ventas.
    let mut avg = Vec::new();
    for wd in 0..7 {
        let (total, days): (i64, i64) = conn.query_row(
            &format!(
                "WITH RECURSIVE d(t) AS (SELECT ?1 UNION ALL SELECT t + 86400000 FROM d WHERE t + 86400000 < ?2)
                 SELECT COALESCE((SELECT SUM(s.total_cents) FROM sales s WHERE {LIVE_SALES}
                          AND s.created_at >= ?1 AND s.created_at < ?2
                          AND CAST(strftime('%w', s.created_at / 1000, 'unixepoch', 'localtime') AS INTEGER) = ?3), 0),
                        (SELECT COUNT(*) FROM d
                          WHERE CAST(strftime('%w', t / 1000, 'unixepoch', 'localtime') AS INTEGER) = ?3)"
            ),
            params![since, end, wd],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if days > 0 {
            avg.push((wd as usize, total as f64 / days as f64));
        }
    }
    let by = |a: &&(usize, f64), b: &&(usize, f64)| a.1.total_cmp(&b.1);
    let (Some(best), Some(worst)) = (avg.iter().max_by(by), avg.iter().min_by(by)) else {
        return Ok(vec![]);
    };
    if avg.len() < 4 || worst.1 <= 0.0 || best.1 / worst.1 < 1.6 {
        return Ok(vec![]);
    }
    let (b, w) = (DAYS_ES[best.0], DAYS_ES[worst.0]);
    Ok(vec![insight(
        SEVERITY_INFO,
        "calendario",
        ((best.1 - worst.1) * 4.0) as i64,
        (
            format!(
                "Las ventas de los {b} son {:.1}× las de los {w}",
                best.1 / worst.1
            ),
            format!(
                "Promedio diario neto: {} en {b} contra {} en {w}.",
                fmt_money(best.1 as i64),
                fmt_money(worst.1 as i64)
            ),
            "Refuerza personal y surtido en el mejor día; el más flojo admite horario reducido.",
        ),
    )])
}

pub(super) fn expenses_vs_profit(conn: &Connection, since: i64, now: i64) -> Result<Vec<Insight>> {
    let profit = totals(conn, since, now)?.profit;
    let expenses: i64 = conn.query_row(
        "SELECT COALESCE(SUM(amount_cents), 0) FROM expenses WHERE voided = 0 AND created_at >= ?1 AND created_at < ?2",
        params![since, now],
        |r| r.get(0),
    )?;
    if expenses <= 0 {
        return Ok(vec![]);
    }
    let net = profit - expenses;
    if net < 0 {
        return Ok(vec![insight(
            SEVERITY_CRITICAL,
            "alerta",
            net.abs(),
            (
                format!("El negocio pierde {} en el período", fmt_money(net.abs())),
                format!(
                    "Utilidad de ventas: {}. Gastos: {}.",
                    fmt_money(profit),
                    fmt_money(expenses)
                ),
                "Revise los gastos más grandes o aumente el margen de los productos más vendidos.",
            ),
        )]);
    }
    let coverage = profit as f64 / expenses as f64;
    if coverage < 1.3 {
        return Ok(vec![insight(
            SEVERITY_WARNING,
            "billetera",
            expenses,
            (
                format!(
                    "Los gastos se comen el {:.0}% de su utilidad",
                    expenses as f64 / profit as f64 * 100.0
                ),
                format!(
                    "Quedan {} libres después de gastos. Un mes de ventas bajas dejaría pérdidas.",
                    fmt_money(net)
                ),
                "Identifique el gasto más grande que pueda reducirse.",
            ),
        )]);
    }
    Ok(vec![insight(SEVERITY_GOOD, "ok", net, (
        format!("Quedan {} libres después de gastos", fmt_money(net)),
        format!("Utilidad {} contra {} de gastos: la utilidad cubre los gastos {coverage:.1} veces.", fmt_money(profit), fmt_money(expenses)),
        "Margen saludable. Considere reinvertir en el inventario de mayor rotación.",
    ))])
}

pub(super) fn out_of_stock_bestsellers(
    conn: &Connection,
    since: i64,
    now: i64,
) -> Result<Vec<Insight>> {
    let rows = pairs(
        conn,
        &format!(
            "SELECT p.name, SUM(i.subtotal_cents) FROM products p
             JOIN sale_items i ON i.product_id = p.id JOIN sales s ON s.id = i.sale_id
             WHERE p.active = 1 AND {LIVE_SALES} AND s.created_at >= ?1 AND s.created_at < ?2
               AND (SELECT COALESCE(SUM(delta_milli), 0) FROM stock_moves m WHERE m.product_id = p.id) <= 0
             GROUP BY p.id HAVING SUM(i.qty_milli) > 0 AND SUM(i.subtotal_cents) > 0
             ORDER BY SUM(i.qty_milli) DESC, p.id LIMIT 5"
        ),
        &[&since, &now],
    )?;
    if rows.is_empty() {
        return Ok(vec![]);
    }
    let lost: i64 = rows.iter().map(|(_, v)| v).sum();
    Ok(vec![insight(
        SEVERITY_CRITICAL,
        "inventario",
        lost,
        (
            plural(
                rows.len(),
                "producto de mayor venta está agotado",
                "productos de mayor venta están agotados",
            ),
            format!(
                "{}. En el período generaron {}, y mientras estén agotados no pueden venderse.",
                names(&rows, 3),
                fmt_money(lost)
            ),
            "Resurtir estos productos es lo que más rápido recupera ventas.",
        ),
    )])
}

/// Subidas de costo del período: producto → (cuánto subió contra la entrada anterior, cuándo).
/// Una sola pasada por las entradas de mercancía en orden; antes cada entrada volvía a leer
/// todas las demás y el tiempo crecía con el cuadrado del historial.
fn cost_rises(conn: &Connection, since: i64, now: i64) -> Result<HashMap<String, (i64, i64)>> {
    let mut stmt = conn.prepare(
        "SELECT json_extract(payload, '$.product_id'),
                CAST(json_extract(payload, '$.unit_cost_cents') AS INTEGER), created_at
         FROM events WHERE kind = 'stock.received' ORDER BY created_at, rowid",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, Option<String>>(0)?,
            r.get::<_, Option<i64>>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })?;
    let mut last_cost: HashMap<String, i64> = HashMap::new();
    let mut rises = HashMap::new();
    for row in rows {
        let (Some(product_id), Some(cost), at) = row? else {
            continue;
        };
        if cost <= 0 {
            continue;
        }
        if let Some(&old) = last_cost.get(&product_id) {
            if at >= since && at < now && cost > old {
                rises.insert(product_id.clone(), (cost - old, at));
            }
        }
        last_cost.insert(product_id, cost);
    }
    Ok(rises)
}

/// Costo de compra que subió sin que el precio de venta se moviera después.
pub(super) fn rising_costs(conn: &Connection, since: i64, now: i64) -> Result<Vec<Insight>> {
    let mut unchanged_price = conn.prepare(
        "SELECT p.name FROM products p
         WHERE p.id = ?1
           AND NOT EXISTS (SELECT 1 FROM price_changes pc
                           WHERE pc.product_id = p.id AND pc.created_at >= ?2)",
    )?;
    let mut squeezed: Vec<(String, i64)> = Vec::new();
    for (product_id, (rise, at)) in cost_rises(conn, since, now)? {
        let name: Option<String> = unchanged_price
            .query_row(params![product_id, at], |r| r.get(0))
            .optional()?;
        if let Some(name) = name {
            squeezed.push((name, rise));
        }
    }
    squeezed.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if squeezed.is_empty() {
        return Ok(vec![]);
    }
    let impact: i64 = squeezed.iter().map(|(_, d)| d).sum::<i64>() * 10;
    Ok(vec![insight(SEVERITY_WARNING, "baja", impact, (
        format!("El margen bajó en {}", plural(squeezed.len(), "producto", "productos")),
        format!("El costo subió y el precio de venta no lo siguió en: {}. Cada pieza deja menos utilidad que antes.", names(&squeezed, 3)),
        "Ajuste el precio de venta o busque otro proveedor.",
    ))])
}

pub(super) fn top_earner(conn: &Connection, since: i64, now: i64) -> Result<Vec<Insight>> {
    let row: Option<(String, i64, i64)> = conn
        .query_row(
            &format!(
                "SELECT i.name, SUM(i.subtotal_cents - (COALESCE(i.unit_cost_cents, 0) * i.qty_milli + 500) / 1000) AS profit,
                        SUM(i.qty_milli)
                 FROM sale_items i JOIN sales s ON s.id = i.sale_id
                 WHERE {LIVE_SALES} AND s.created_at >= ?1 AND s.created_at < ?2 AND i.unit_cost_cents IS NOT NULL
                 GROUP BY i.product_id, i.name HAVING profit > 0 ORDER BY profit DESC LIMIT 1"
            ),
            params![since, now],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .ok();
    let Some((name, profit, qty_milli)) = row else {
        return Ok(vec![]);
    };
    Ok(vec![insight(
        SEVERITY_GOOD,
        "estrella",
        profit,
        (
            format!("{name} es el producto que más utilidad genera"),
            format!(
                "{} de ganancia con {} piezas en el período.",
                fmt_money(profit),
                qty_milli as f64 / 1000.0
            ),
            "Manténgalo surtido y visible: es el producto más rentable.",
        ),
    )])
}
