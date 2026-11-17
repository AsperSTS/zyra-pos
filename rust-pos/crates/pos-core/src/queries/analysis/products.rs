//! Productos: cuáles dejan más ganancia, cuáles se repiten y qué se lleva junto.
//!
//! La ganancia solo cuenta renglones con costo registrado; un producto sin costo no aparece
//! como «el que deja menos», simplemente no se puede medir.

use rusqlite::{params, Connection};
use serde::Serialize;
use ts_rs::TS;

use super::super::dashboard::{totals, LIVE};
use crate::error::Result;

/// Ganancia de un renglón: venta menos costo (redondeado como en el panel).
const LINE_PROFIT: &str = "i.subtotal_cents - (i.unit_cost_cents * i.qty_milli + 500) / 1000";
/// Tickets de más renglones no se cruzan por pares: el cruce crece con el cuadrado.
const MAX_LINES_FOR_PAIRS: i64 = 25;
const MIN_TOGETHER: i64 = 3;
const DAY_MS: i64 = 86_400_000;

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ProductProfit {
    pub product_id: Option<String>,
    pub name: String,
    pub qty_milli: i64,
    /// Ventas de los renglones con costo registrado.
    pub revenue_cents: i64,
    pub profit_cents: i64,
    pub margin_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ProductRepeat {
    pub product_id: Option<String>,
    pub name: String,
    pub tickets: i64,
    /// Días distintos en que se vendió.
    pub days: i64,
    /// Cada cuántos días se vende, en promedio, dentro del rango.
    pub every_days: Option<f64>,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ProductPair {
    pub first: String,
    pub second: String,
    pub together: i64,
    /// De cada 100 tickets del producto que menos se vende, cuántos llevan también el otro.
    pub share_of_rarer_pct: f64,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CategoryProfit {
    pub category: String,
    pub revenue_cents: i64,
    pub profit_cents: i64,
    pub margin_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ProductsAnalysis {
    pub top_profit: Vec<ProductProfit>,
    pub categories: Vec<CategoryProfit>,
    pub repeats: Vec<ProductRepeat>,
    pub pairs: Vec<ProductPair>,
    /// Qué parte de las ventas tiene costo registrado: de ahí sale toda la ganancia.
    pub cost_coverage_pct: Option<f64>,
}

pub fn products_analysis(conn: &Connection, from: i64, to: i64) -> Result<ProductsAnalysis> {
    let t = totals(conn, from, to)?;
    let net = t.revenue();
    Ok(ProductsAnalysis {
        top_profit: top_profit(conn, from, to)?,
        categories: categories(conn, from, to)?,
        repeats: repeats(conn, from, to)?,
        pairs: pairs(conn, from, to)?,
        cost_coverage_pct: (net > 0)
            .then(|| (net - t.unknown_revenue).max(0) as f64 / net as f64 * 100.0),
    })
}

fn margin(profit: i64, revenue: i64) -> Option<f64> {
    (revenue > 0).then(|| profit as f64 / revenue as f64 * 100.0)
}

fn top_profit(conn: &Connection, from: i64, to: i64) -> Result<Vec<ProductProfit>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT i.product_id, MAX(i.name), SUM(i.qty_milli), SUM(i.subtotal_cents),
                SUM({LINE_PROFIT}) AS profit
         FROM sale_items i JOIN sales s ON s.id = i.sale_id
         WHERE {LIVE} AND s.created_at >= ?1 AND s.created_at < ?2
           AND i.unit_cost_cents IS NOT NULL
         GROUP BY COALESCE(i.product_id, i.name) ORDER BY profit DESC LIMIT 15"
    ))?;
    let rows = stmt.query_map(params![from, to], |r| {
        let (revenue, profit): (i64, i64) = (r.get(3)?, r.get(4)?);
        Ok(ProductProfit {
            product_id: r.get(0)?,
            name: r.get(1)?,
            qty_milli: r.get(2)?,
            revenue_cents: revenue,
            profit_cents: profit,
            margin_pct: margin(profit, revenue),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn categories(conn: &Connection, from: i64, to: i64) -> Result<Vec<CategoryProfit>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT COALESCE(NULLIF(p.category, ''), 'Sin categoría'),
                SUM(i.subtotal_cents), SUM({LINE_PROFIT}) AS profit
         FROM sale_items i JOIN sales s ON s.id = i.sale_id
         LEFT JOIN products p ON p.id = i.product_id
         WHERE {LIVE} AND s.created_at >= ?1 AND s.created_at < ?2
           AND i.unit_cost_cents IS NOT NULL
         GROUP BY 1 ORDER BY profit DESC LIMIT 8"
    ))?;
    let rows = stmt.query_map(params![from, to], |r| {
        let (revenue, profit): (i64, i64) = (r.get(1)?, r.get(2)?);
        Ok(CategoryProfit {
            category: r.get(0)?,
            revenue_cents: revenue,
            profit_cents: profit,
            margin_pct: margin(profit, revenue),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Días que abarcan las ventas del rango (mínimo uno).
fn span_days(conn: &Connection, from: i64, to: i64) -> Result<f64> {
    let (first, last): (Option<i64>, Option<i64>) = conn.query_row(
        &format!(
            "SELECT MIN(s.created_at), MAX(s.created_at) FROM sales s
             WHERE {LIVE} AND s.created_at >= ?1 AND s.created_at < ?2"
        ),
        params![from, to],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(match (first, last) {
        (Some(a), Some(b)) => ((b - a) / DAY_MS + 1) as f64,
        _ => 1.0,
    })
}

fn repeats(conn: &Connection, from: i64, to: i64) -> Result<Vec<ProductRepeat>> {
    let span = span_days(conn, from, to)?;
    let mut stmt = conn.prepare(&format!(
        "SELECT i.product_id, MAX(i.name), COUNT(DISTINCT i.sale_id),
                COUNT(DISTINCT strftime('%Y-%m-%d', s.created_at / 1000, 'unixepoch', 'localtime'))
         FROM sale_items i JOIN sales s ON s.id = i.sale_id
         WHERE {LIVE} AND s.created_at >= ?1 AND s.created_at < ?2
         GROUP BY COALESCE(i.product_id, i.name)
         ORDER BY 3 DESC, 2 LIMIT 15"
    ))?;
    let rows = stmt.query_map(params![from, to], |r| {
        let days: i64 = r.get(3)?;
        Ok(ProductRepeat {
            product_id: r.get(0)?,
            name: r.get(1)?,
            tickets: r.get(2)?,
            days,
            every_days: (days > 0).then(|| span / days as f64),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Pares de productos que van en el mismo ticket (al menos `MIN_TOGETHER` veces).
fn pairs(conn: &Connection, from: i64, to: i64) -> Result<Vec<ProductPair>> {
    let mut stmt = conn.prepare(&format!(
        "WITH lines AS (
            SELECT DISTINCT i.sale_id, i.product_id
            FROM sale_items i JOIN sales s ON s.id = i.sale_id
            WHERE {LIVE} AND s.created_at >= ?1 AND s.created_at < ?2
              AND i.product_id IS NOT NULL
              AND (SELECT COUNT(*) FROM sale_items x WHERE x.sale_id = i.sale_id) <= ?3
         ), freq AS (SELECT product_id, COUNT(*) AS n FROM lines GROUP BY product_id)
         SELECT a.product_id, b.product_id, COUNT(*) AS together, fa.n, fb.n
         FROM lines a
         JOIN lines b ON b.sale_id = a.sale_id AND a.product_id < b.product_id
         JOIN freq fa ON fa.product_id = a.product_id
         JOIN freq fb ON fb.product_id = b.product_id
         GROUP BY a.product_id, b.product_id
         HAVING together >= ?4
         ORDER BY together DESC, a.product_id, b.product_id LIMIT 10"
    ))?;
    let rows = stmt.query_map(params![from, to, MAX_LINES_FOR_PAIRS, MIN_TOGETHER], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, i64>(3)?.min(r.get::<_, i64>(4)?),
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (a, b, together, rarer) = row?;
        out.push(ProductPair {
            first: product_name(conn, &a)?,
            second: product_name(conn, &b)?,
            together,
            share_of_rarer_pct: together as f64 / rarer.max(1) as f64 * 100.0,
        });
    }
    Ok(out)
}

fn product_name(conn: &Connection, id: &str) -> Result<String> {
    let name: Option<String> = conn
        .query_row("SELECT name FROM products WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .ok();
    Ok(name.unwrap_or_else(|| id.to_string()))
}
