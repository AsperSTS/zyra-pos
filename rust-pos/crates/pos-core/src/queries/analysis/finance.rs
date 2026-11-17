//! Finanzas: de la venta a la utilidad, gastos, punto de equilibrio y faltantes de caja.
//!
//! La utilidad solo cuenta lo que tiene costo registrado; cuánto de las ventas es eso se
//! dice siempre (`cost_coverage_pct`). Con cobertura baja el resultado es una cota, no una cifra.

use rusqlite::{params, Connection};
use serde::Serialize;
use ts_rs::TS;

use super::super::dashboard::totals;
use super::common::{data_until, month_label};
use crate::error::Result;

const MONTH_MS: f64 = 30.4375 * 86_400_000.0;

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Waterfall {
    pub gross_cents: i64,
    pub refunds_cents: i64,
    pub net_sales_cents: i64,
    /// Ventas netas cuyo costo no está registrado: no se pueden restar.
    pub unknown_cost_sales_cents: i64,
    /// Costo de lo vendido con costo conocido.
    pub cost_cents: i64,
    pub profit_cents: i64,
    pub cost_coverage_pct: Option<f64>,
    pub expenses_cents: i64,
    /// Utilidad menos gastos.
    pub result_cents: i64,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ExpenseSlice {
    pub category: String,
    pub cents: i64,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ShortfallMonth {
    pub month: String,
    pub label: String,
    pub closes: i64,
    pub shortfall_cents: i64,
    pub surplus_cents: i64,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct FinanceAnalysis {
    pub waterfall: Waterfall,
    pub expenses: Vec<ExpenseSlice>,
    pub monthly_expenses_cents: i64,
    /// Ventas netas promedio por mes del rango.
    pub monthly_sales_cents: i64,
    /// Margen sobre lo que tiene costo registrado.
    pub margin_pct: Option<f64>,
    /// Venta mensual que cubre los gastos del mes con ese margen.
    pub breakeven_cents: Option<i64>,
    pub shortfalls: Vec<ShortfallMonth>,
    /// Cierres sin conteo del rango: no tienen faltante que contar (R38).
    pub uncounted_closes: i64,
}

pub fn finance_analysis(
    conn: &Connection,
    from: i64,
    to: i64,
    now_ms: i64,
) -> Result<FinanceAnalysis> {
    let t = totals(conn, from, to)?;
    let expenses = expenses_by_category(conn, from, to)?;
    let expenses_cents: i64 = expenses.iter().map(|e| e.cents).sum();
    let net = t.revenue();
    let known = (net - t.unknown_revenue).max(0);
    let cost = (known - t.profit).max(0);
    let months = months_in_range(conn, from, to, now_ms)?;
    let monthly_expenses = (expenses_cents as f64 / months).round() as i64;
    let margin_pct = (known > 0).then(|| t.profit as f64 / known as f64 * 100.0);
    Ok(FinanceAnalysis {
        waterfall: Waterfall {
            gross_cents: t.gross,
            refunds_cents: t.refunds,
            net_sales_cents: net,
            unknown_cost_sales_cents: t.unknown_revenue,
            cost_cents: cost,
            profit_cents: t.profit,
            cost_coverage_pct: (net > 0).then(|| known as f64 / net as f64 * 100.0),
            expenses_cents,
            result_cents: t.profit - expenses_cents,
        },
        breakeven_cents: margin_pct
            .filter(|m| *m > 0.0)
            .map(|m| (monthly_expenses as f64 / (m / 100.0)).round() as i64),
        margin_pct,
        monthly_expenses_cents: monthly_expenses,
        monthly_sales_cents: (net as f64 / months).round() as i64,
        expenses,
        shortfalls: shortfalls(conn, from, to)?,
        uncounted_closes: uncounted_closes(conn, from, to)?,
    })
}

/// Meses que abarca el rango con datos (mínimo uno), para promediar gastos por mes.
fn months_in_range(conn: &Connection, from: i64, to: i64, now_ms: i64) -> Result<f64> {
    let start = conn.query_row(
        "SELECT MIN(created_at) FROM sales WHERE created_at >= ?1 AND created_at < ?2",
        params![from, to],
        |r| r.get::<_, Option<i64>>(0),
    )?;
    let end = data_until(conn, now_ms)?.map(|until| until.min(to));
    Ok(match (start, end) {
        (Some(a), Some(b)) if b > a => ((b - a) as f64 / MONTH_MS).max(1.0),
        _ => 1.0,
    })
}

fn expenses_by_category(conn: &Connection, from: i64, to: i64) -> Result<Vec<ExpenseSlice>> {
    let mut stmt = conn.prepare(
        "SELECT e.category, SUM(e.amount_cents) AS total FROM expenses e
         WHERE e.voided = 0
           AND NOT EXISTS (SELECT 1 FROM expense_voids ev WHERE ev.expense_id = e.id)
           AND e.created_at >= ?1 AND e.created_at < ?2
         GROUP BY e.category ORDER BY total DESC",
    )?;
    let rows = stmt.query_map(params![from, to], |r| {
        Ok(ExpenseSlice {
            category: r.get(0)?,
            cents: r.get(1)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Faltantes y sobrantes por mes de los cierres con conteo.
fn shortfalls(conn: &Connection, from: i64, to: i64) -> Result<Vec<ShortfallMonth>> {
    let mut stmt = conn.prepare(
        "SELECT strftime('%Y-%m', closed_at / 1000, 'unixepoch', 'localtime') AS m, COUNT(*),
                SUM(CASE WHEN difference_cents < 0 THEN -difference_cents ELSE 0 END),
                SUM(CASE WHEN difference_cents > 0 THEN difference_cents ELSE 0 END)
         FROM cash_closes
         WHERE declared_cents IS NOT NULL AND closed_at >= ?1 AND closed_at < ?2
         GROUP BY m ORDER BY m",
    )?;
    let rows = stmt.query_map(params![from, to], |r| {
        let month: String = r.get(0)?;
        Ok(ShortfallMonth {
            label: month_label(&month),
            month,
            closes: r.get(1)?,
            shortfall_cents: r.get(2)?,
            surplus_cents: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn uncounted_closes(conn: &Connection, from: i64, to: i64) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM cash_closes
         WHERE declared_cents IS NULL AND closed_at >= ?1 AND closed_at < ?2",
        params![from, to],
        |r| r.get(0),
    )?)
}
