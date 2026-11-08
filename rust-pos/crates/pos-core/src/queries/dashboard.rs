//! Dashboard con comparaciones justas (T2.9 / T7.7).
//!
//! Cada período se compara contra **el mismo tramo** del período anterior: a las 11:00
//! del jueves, "hoy" (00:00–11:00) se compara con ayer (00:00–11:00), no con ayer
//! completo. Si el período anterior no tuvo ventas, no hay tendencia (nunca un "+100 %").
//! La utilidad solo se calcula para quien puede ver reportes.

use rusqlite::{params, Connection};
use serde::Serialize;
use ts_rs::TS;

use super::dashboard_parts::{alerts, busiest_hour, categories, payments, series, top_products};
use crate::error::{Error, Result};

/// Venta vigente: cerrada y sin cancelación.
pub(super) const LIVE: &str = "s.status = 'cerrada'
    AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    Today,
    Week,
    Month,
    Year,
}

impl Period {
    pub fn parse(text: &str) -> Result<Self> {
        match text {
            "hoy" => Ok(Self::Today),
            "semana" => Ok(Self::Week),
            "mes" => Ok(Self::Month),
            "anio" => Ok(Self::Year),
            _ => Err(Error::msg("Período no válido.")),
        }
    }

    /// Modificadores de SQLite para el inicio del período y del anterior.
    fn modifiers(self) -> (&'static str, &'static str) {
        match self {
            Self::Today => ("'start of day'", "'start of day', '-1 day'"),
            Self::Week => (
                "'-6 days', 'weekday 1'",
                "'-6 days', 'weekday 1', '-7 days'",
            ),
            Self::Month => ("'start of month'", "'start of month', '-1 month'"),
            Self::Year => ("'start of year'", "'start of year', '-1 year'"),
        }
    }
}

/// Ventana [start, end) del período y la del tramo equivalente anterior, en ms.
#[derive(Debug, Clone, Copy, Serialize, TS, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct PeriodWindow {
    pub start: i64,
    pub end: i64,
    pub previous_start: i64,
    pub previous_end: i64,
}

fn local_ms(conn: &Connection, now_ms: i64, mods: &str) -> Result<i64> {
    // `mods` sale de constantes de este módulo, nunca de datos del usuario.
    let sql = format!(
        "SELECT CAST(strftime('%s', datetime(?1 / 1000, 'unixepoch', 'localtime'), {mods}, 'utc') AS INTEGER) * 1000"
    );
    Ok(conn.query_row(&sql, params![now_ms], |r| r.get(0))?)
}

pub fn window_for(conn: &Connection, period: Period, now_ms: i64) -> Result<PeriodWindow> {
    let (cur, prev) = period.modifiers();
    let start = local_ms(conn, now_ms, cur)?;
    let previous_start = local_ms(conn, now_ms, prev)?;
    // Mismo tramo transcurrido; sin pasar del inicio del período actual (meses de distinto largo).
    let previous_end = (previous_start + (now_ms - start)).min(start);
    Ok(PeriodWindow {
        start,
        end: now_ms,
        previous_start,
        previous_end,
    })
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Metric {
    pub value: i64,
    pub previous: i64,
    /// `None` cuando antes fue cero o los datos anteriores están incompletos.
    pub change_pct: Option<f64>,
}

fn metric(value: i64, previous: i64, comparable: bool) -> Metric {
    let change_pct = if comparable && previous > 0 {
        Some((value - previous) as f64 / previous as f64 * 100.0)
    } else {
        None
    };
    Metric {
        value,
        previous,
        change_pct,
    }
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct SeriesPoint {
    pub label: String,
    pub value_cents: i64,
    pub is_current: bool,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CategoryShare {
    pub name: String,
    pub revenue_cents: i64,
    pub share_pct: f64,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ProductRank {
    pub product_id: Option<String>,
    pub name: String,
    pub qty_milli: i64,
    pub revenue_cents: i64,
    pub profit_cents: Option<i64>,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct PaymentShare {
    pub method: String,
    pub total_cents: i64,
    pub share_pct: f64,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DashboardAlert {
    pub key: String,
    pub severity: String,
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DashboardData {
    pub window: PeriodWindow,
    pub revenue: Metric,
    pub tickets: Metric,
    pub avg_ticket: Metric,
    pub items_milli: i64,
    pub profit: Option<Metric>,
    pub margin_pct: Option<f64>,
    pub cost_coverage_pct: Option<f64>,
    pub gross_revenue_cents: i64,
    pub refunds_cents: i64,
    pub comparable: bool,
    pub series: Vec<SeriesPoint>,
    pub categories: Vec<CategoryShare>,
    pub top_products: Vec<ProductRank>,
    pub payments: Vec<PaymentShare>,
    pub busiest_hour: Option<String>,
    pub alerts: Vec<DashboardAlert>,
}

#[derive(Default)]
pub(super) struct Totals {
    pub(super) tickets: i64,
    pub(super) gross: i64,
    pub(super) refunds: i64,
    pub(super) items_milli: i64,
    pub(super) profit: i64,
    pub(super) known_revenue: i64,
    pub(super) unknown_revenue: i64,
}

impl Totals {
    pub(super) fn revenue(&self) -> i64 {
        self.gross - self.refunds
    }
}

pub(super) fn totals(conn: &Connection, from: i64, to: i64) -> Result<Totals> {
    let (tickets, gross): (i64, i64) = conn.query_row(
        &format!(
            "SELECT COUNT(*), COALESCE(SUM(s.total_cents), 0) FROM sales s
             WHERE {LIVE} AND s.created_at >= ?1 AND s.created_at < ?2"
        ),
        params![from, to],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let (items_milli, profit, known, unknown): (i64, i64, i64, i64) = conn.query_row(
        &format!(
            "SELECT COALESCE(SUM(i.qty_milli), 0),
                    COALESCE(SUM(CASE WHEN i.unit_cost_cents IS NOT NULL
                        THEN i.subtotal_cents - (i.unit_cost_cents * i.qty_milli + 500) / 1000 END), 0),
                    COALESCE(SUM(CASE WHEN i.unit_cost_cents IS NOT NULL THEN i.subtotal_cents END), 0),
                    COALESCE(SUM(CASE WHEN i.unit_cost_cents IS NULL THEN i.subtotal_cents END), 0)
             FROM sale_items i JOIN sales s ON s.id = i.sale_id
             WHERE {LIVE} AND s.created_at >= ?1 AND s.created_at < ?2"
        ),
        params![from, to],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let (refunds, refund_cost): (i64, i64) = conn.query_row(
        "SELECT COALESCE(SUM(sr.amount_cents), 0),
                COALESCE((SELECT SUM((l.qty_milli * si.unit_cost_cents + 500) / 1000)
                          FROM sale_refund_lines l
                          JOIN sale_refunds r2 ON r2.refund_id = l.refund_id
                          JOIN sale_items si ON si.id = l.sale_item_id
                          WHERE r2.created_at >= ?1 AND r2.created_at < ?2
                            AND si.unit_cost_cents IS NOT NULL), 0)
         FROM sale_refunds sr WHERE sr.created_at >= ?1 AND sr.created_at < ?2",
        params![from, to],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(Totals {
        tickets,
        gross,
        refunds,
        items_milli,
        profit: (profit - (refunds - refund_cost)).max(0),
        known_revenue: known,
        unknown_revenue: unknown,
    })
}

/// ¿Hay registro completo del período anterior? Falso si el negocio empezó después.
fn comparable(conn: &Connection, w: &PeriodWindow) -> Result<bool> {
    let first: Option<i64> =
        conn.query_row("SELECT MIN(created_at) FROM sales", [], |r| r.get(0))?;
    Ok(first.is_none_or(|f| f <= w.previous_start))
}

/// Todo lo que la pantalla necesita en una llamada. `can_see_profit` = permiso `ver_reportes`.
pub fn dashboard(
    conn: &Connection,
    period: Period,
    now_ms: i64,
    can_see_profit: bool,
) -> Result<DashboardData> {
    let window = window_for(conn, period, now_ms)?;
    let cur = totals(conn, window.start, window.end)?;
    let prev = totals(conn, window.previous_start, window.previous_end)?;
    let cmp = comparable(conn, &window)?;
    let avg = |t: &Totals| {
        if t.tickets > 0 {
            t.revenue() / t.tickets
        } else {
            0
        }
    };

    let profit = can_see_profit.then(|| metric(cur.profit, prev.profit, cmp));
    let margin_pct = (can_see_profit && cur.known_revenue > 0)
        .then(|| cur.profit as f64 / cur.known_revenue as f64 * 100.0);
    let total_items = cur.known_revenue + cur.unknown_revenue;
    let cost_coverage_pct = (can_see_profit && total_items > 0)
        .then(|| cur.known_revenue as f64 / total_items as f64 * 100.0);

    let series = series(conn, period, &window, now_ms)?;
    let busiest_hour = busiest_hour(conn, &window)?;
    Ok(DashboardData {
        revenue: metric(cur.revenue(), prev.revenue(), cmp),
        tickets: metric(cur.tickets, prev.tickets, cmp),
        avg_ticket: metric(avg(&cur), avg(&prev), cmp),
        items_milli: cur.items_milli,
        profit,
        margin_pct,
        cost_coverage_pct,
        gross_revenue_cents: cur.gross,
        refunds_cents: cur.refunds,
        comparable: cmp,
        series,
        categories: categories(conn, &window)?,
        top_products: top_products(conn, &window, can_see_profit)?,
        payments: payments(conn, &window)?,
        busiest_hour,
        alerts: alerts(conn)?,
        window,
    })
}
