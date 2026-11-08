//! Generadores de insights que necesitan agregados por día, gasto o producto (T7.7).

use rusqlite::{params, Connection};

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

/// Costo de compra que subió sin que el precio de venta se moviera después.
pub(super) fn rising_costs(conn: &Connection, since: i64, now: i64) -> Result<Vec<Insight>> {
    let squeezed = pairs(
        conn,
        "SELECT p.name, c.new_cost - c.old_cost FROM (
            SELECT e.product_id AS pid, e.cost AS new_cost, e.at AS at,
                   (SELECT e2.cost FROM (
                        SELECT json_extract(payload, '$.product_id') AS product_id,
                               json_extract(payload, '$.unit_cost_cents') AS cost, created_at AS at
                        FROM events WHERE kind = 'stock.received') e2
                    WHERE e2.product_id = e.product_id AND e2.at < e.at AND e2.cost > 0
                    ORDER BY e2.at DESC LIMIT 1) AS old_cost
            FROM (SELECT json_extract(payload, '$.product_id') AS product_id,
                         json_extract(payload, '$.unit_cost_cents') AS cost, created_at AS at
                  FROM events WHERE kind = 'stock.received') e
            WHERE e.at >= ?1 AND e.at < ?2 AND e.cost > 0
         ) c JOIN products p ON p.id = c.pid
         WHERE c.old_cost IS NOT NULL AND c.new_cost > c.old_cost
           AND NOT EXISTS (SELECT 1 FROM price_changes pc WHERE pc.product_id = c.pid AND pc.created_at >= c.at)
         GROUP BY p.id ORDER BY 2 DESC",
        &[&since, &now],
    )?;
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
