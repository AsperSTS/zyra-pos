//! Ventas: contra el año anterior, meta, cuándo se vende y mejores días.
//!
//! La meta no se inventa: es lo vendido el mismo mes del año anterior (como en el reporte del
//! dueño). Solo se comparan meses completos que tienen ese mes anterior.

use std::collections::BTreeMap;

use rusqlite::{params, Connection};
use serde::Serialize;
use ts_rs::TS;

use super::super::dashboard::LIVE;
use super::common::{
    complete_month_keys, data_until, month_label, month_of, monthly, year_before, MonthTotals,
};
use crate::error::Result;

const WEEKDAYS: [&str; 7] = [
    "Lunes",
    "Martes",
    "Miércoles",
    "Jueves",
    "Viernes",
    "Sábado",
    "Domingo",
];

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct MonthPoint {
    /// «2026-04».
    pub month: String,
    /// «Abr 2026».
    pub label: String,
    pub cents: i64,
    pub tickets: i64,
    /// Lo vendido el mismo mes un año antes; `None` si no hay historia de ese mes.
    pub previous_year_cents: Option<i64>,
    /// `false` en el mes en el que están los últimos datos (todavía no termina).
    pub complete: bool,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct YearBlock {
    /// «Abr 2025 – Mar 2026».
    pub label: String,
    pub months: usize,
    pub cents: i64,
    pub tickets: i64,
    pub avg_ticket_cents: i64,
    /// Doce meses completos; el último bloque puede tener menos.
    pub complete: bool,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct SalesGoal {
    pub actual_cents: i64,
    pub goal_cents: i64,
    pub pct: f64,
    pub months: usize,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct WeekdayStat {
    pub name: String,
    /// Promedio de un día con ventas.
    pub avg_cents: i64,
    pub days: i64,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct PayDays {
    pub pay_avg_cents: i64,
    pub other_avg_cents: i64,
    pub pay_days: i64,
    pub other_days: i64,
    /// Cuánto más (o menos) se vende en día de quincena; `None` sin con qué comparar.
    pub diff_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DayRank {
    /// «2025-12-24».
    pub date: String,
    pub weekday: String,
    pub cents: i64,
    pub tickets: i64,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct SalesAnalysis {
    /// Última venta: hasta aquí llegan los datos.
    pub data_until: Option<i64>,
    pub months: Vec<MonthPoint>,
    pub years: Vec<YearBlock>,
    pub goal: Option<SalesGoal>,
    pub weekdays: Vec<WeekdayStat>,
    /// 7 días (lunes a domingo) × 24 horas, en centavos vendidos; 168 valores.
    pub heat: Vec<i64>,
    pub pay_days: Option<PayDays>,
    pub best_days: Vec<DayRank>,
}

struct Day {
    date: String,
    /// 0 = lunes … 6 = domingo.
    weekday: usize,
    cents: i64,
    tickets: i64,
}

/// Todo el análisis de ventas del rango `[from, to)`. La historia completa se usa para las
/// comparaciones contra el año anterior y por bloques de doce meses.
pub fn sales_analysis(conn: &Connection, from: i64, to: i64, now_ms: i64) -> Result<SalesAnalysis> {
    let until = data_until(conn, now_ms)?;
    let by_month = monthly(conn)?;
    let complete = match until {
        Some(ms) => complete_month_keys(conn, ms)?,
        None => vec![],
    };
    let days = daily(conn, from, to)?;
    let months = month_points(conn, &by_month, &complete, from, to)?;
    Ok(SalesAnalysis {
        data_until: until,
        goal: goal(&months),
        years: year_blocks(&by_month, &complete),
        months,
        weekdays: weekdays(&days),
        heat: heat(conn, from, to)?,
        pay_days: pay_days(&days),
        best_days: best_days(days),
    })
}

fn month_points(
    conn: &Connection,
    by_month: &BTreeMap<String, MonthTotals>,
    complete: &[String],
    from: i64,
    to: i64,
) -> Result<Vec<MonthPoint>> {
    let first = month_of(conn, from)?;
    let last = month_of(conn, to - 1)?;
    Ok(by_month
        .iter()
        .filter(|(month, _)| **month >= first && **month <= last)
        .map(|(month, totals)| MonthPoint {
            month: month.clone(),
            label: month_label(month),
            cents: totals.cents,
            tickets: totals.tickets,
            previous_year_cents: year_before(month)
                .and_then(|before| by_month.get(&before))
                .map(|t| t.cents),
            complete: complete.contains(month),
        })
        .collect())
}

/// Lo vendido contra lo vendido en los mismos meses del año anterior (solo meses completos).
fn goal(months: &[MonthPoint]) -> Option<SalesGoal> {
    let comparable: Vec<&MonthPoint> = months
        .iter()
        .filter(|m| m.complete && m.previous_year_cents.is_some_and(|p| p > 0))
        .collect();
    let goal_cents: i64 = comparable
        .iter()
        .filter_map(|m| m.previous_year_cents)
        .sum();
    if comparable.is_empty() || goal_cents <= 0 {
        return None;
    }
    let actual_cents: i64 = comparable.iter().map(|m| m.cents).sum();
    Some(SalesGoal {
        actual_cents,
        goal_cents,
        pct: actual_cents as f64 / goal_cents as f64 * 100.0,
        months: comparable.len(),
    })
}

/// Bloques de doce meses completos desde el primer mes completo: «Abr 2025 – Mar 2026».
fn year_blocks(by_month: &BTreeMap<String, MonthTotals>, complete: &[String]) -> Vec<YearBlock> {
    complete
        .chunks(12)
        .filter_map(|chunk| {
            let (first, last) = (chunk.first()?, chunk.last()?);
            let totals = chunk.iter().filter_map(|m| by_month.get(m)).fold(
                MonthTotals::default(),
                |acc, t| MonthTotals {
                    cents: acc.cents + t.cents,
                    tickets: acc.tickets + t.tickets,
                },
            );
            Some(YearBlock {
                label: format!("{} – {}", month_label(first), month_label(last)),
                months: chunk.len(),
                cents: totals.cents,
                tickets: totals.tickets,
                avg_ticket_cents: if totals.tickets > 0 {
                    totals.cents / totals.tickets
                } else {
                    0
                },
                complete: chunk.len() == 12,
            })
        })
        .collect()
}

/// Un renglón por día con ventas dentro del rango.
fn daily(conn: &Connection, from: i64, to: i64) -> Result<Vec<Day>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT strftime('%Y-%m-%d', s.created_at / 1000, 'unixepoch', 'localtime') AS d,
                CAST(strftime('%w', s.created_at / 1000, 'unixepoch', 'localtime') AS INTEGER),
                SUM(s.total_cents), COUNT(*)
         FROM sales s WHERE {LIVE} AND s.created_at >= ?1 AND s.created_at < ?2
         GROUP BY d ORDER BY d"
    ))?;
    let rows = stmt.query_map(params![from, to], |r| {
        let sunday_first: i64 = r.get(1)?;
        Ok(Day {
            date: r.get(0)?,
            weekday: ((sunday_first + 6) % 7) as usize,
            cents: r.get(2)?,
            tickets: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn weekdays(days: &[Day]) -> Vec<WeekdayStat> {
    WEEKDAYS
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let mine: Vec<&Day> = days.iter().filter(|d| d.weekday == index).collect();
            let total: i64 = mine.iter().map(|d| d.cents).sum();
            WeekdayStat {
                name: (*name).to_string(),
                avg_cents: if mine.is_empty() {
                    0
                } else {
                    total / mine.len() as i64
                },
                days: mine.len() as i64,
            }
        })
        .collect()
}

/// Día de quincena: del 14 al 16 y del 29 al 2 (cobro de la quincena y de fin de mes).
fn is_pay_day(date: &str) -> bool {
    let day: u32 = date.get(8..10).and_then(|d| d.parse().ok()).unwrap_or(0);
    (14..=16).contains(&day) || day >= 29 || day <= 2
}

fn pay_days(days: &[Day]) -> Option<PayDays> {
    let (pay, other): (Vec<&Day>, Vec<&Day>) = days.iter().partition(|d| is_pay_day(&d.date));
    let avg = |set: &[&Day]| {
        if set.is_empty() {
            0
        } else {
            set.iter().map(|d| d.cents).sum::<i64>() / set.len() as i64
        }
    };
    if pay.is_empty() && other.is_empty() {
        return None;
    }
    let (pay_avg, other_avg) = (avg(&pay), avg(&other));
    Some(PayDays {
        pay_avg_cents: pay_avg,
        other_avg_cents: other_avg,
        pay_days: pay.len() as i64,
        other_days: other.len() as i64,
        diff_pct: (!pay.is_empty() && other_avg > 0)
            .then(|| (pay_avg - other_avg) as f64 / other_avg as f64 * 100.0),
    })
}

fn best_days(mut days: Vec<Day>) -> Vec<DayRank> {
    days.sort_by(|a, b| b.cents.cmp(&a.cents).then_with(|| a.date.cmp(&b.date)));
    days.into_iter()
        .take(10)
        .map(|d| DayRank {
            weekday: WEEKDAYS.get(d.weekday).copied().unwrap_or("").to_string(),
            date: d.date,
            cents: d.cents,
            tickets: d.tickets,
        })
        .collect()
}

/// Mapa de calor: lunes a domingo por hora, en centavos vendidos.
fn heat(conn: &Connection, from: i64, to: i64) -> Result<Vec<i64>> {
    let mut grid = vec![0i64; 7 * 24];
    let mut stmt = conn.prepare(&format!(
        "SELECT CAST(strftime('%w', s.created_at / 1000, 'unixepoch', 'localtime') AS INTEGER),
                CAST(strftime('%H', s.created_at / 1000, 'unixepoch', 'localtime') AS INTEGER),
                SUM(s.total_cents)
         FROM sales s WHERE {LIVE} AND s.created_at >= ?1 AND s.created_at < ?2
         GROUP BY 1, 2"
    ))?;
    let rows = stmt.query_map(params![from, to], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })?;
    for row in rows {
        let (sunday_first, hour, cents) = row?;
        let slot = ((sunday_first + 6) % 7) * 24 + hour;
        if let Some(cell) = usize::try_from(slot).ok().and_then(|i| grid.get_mut(i)) {
            *cell += cents;
        }
    }
    Ok(grid)
}
