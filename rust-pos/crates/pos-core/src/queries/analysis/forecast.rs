//! Pronóstico de los próximos doce meses, con prueba de cuál método acierta más.
//!
//! Es una estimación, no una promesa: se apoya en los meses completos que ya pasaron. Cada
//! método se prueba contra los últimos meses (como si no se supieran) y se usa el que menos
//! se equivocó. Con menos de 15 meses completos no se pronostica nada.

use rusqlite::Connection;
use serde::Serialize;
use ts_rs::TS;

use super::common::{complete_month_keys, data_until, month_label, monthly};
use crate::error::Result;

const MIN_MONTHS: usize = 15;
const BACKTEST_MONTHS: usize = 6;
const HORIZON: usize = 12;
const HISTORY_SHOWN: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Method {
    SameLastYear,
    GrownLastYear,
    RecentAverage,
}

impl Method {
    const ALL: [Method; 3] = [
        Method::SameLastYear,
        Method::GrownLastYear,
        Method::RecentAverage,
    ];

    fn name(self) -> &'static str {
        match self {
            Method::SameLastYear => "Igual que el año pasado",
            Method::GrownLastYear => "Año anterior ajustado por crecimiento",
            Method::RecentAverage => "Promedio de los últimos 3 meses",
        }
    }
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct HistoryPoint {
    pub month: String,
    pub label: String,
    pub cents: i64,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ForecastMonth {
    pub month: String,
    pub label: String,
    pub cents: i64,
    pub low_cents: i64,
    pub high_cents: i64,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct BacktestResult {
    pub method: String,
    /// Error promedio de la prueba, en por ciento de lo realmente vendido.
    pub error_pct: f64,
    pub chosen: bool,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ForecastAnalysis {
    pub history: Vec<HistoryPoint>,
    pub months: Vec<ForecastMonth>,
    pub method: Option<String>,
    pub error_pct: Option<f64>,
    pub backtest: Vec<BacktestResult>,
    pub notes: Vec<String>,
}

/// Suma de `count` valores que terminan `from_end` lugares antes del final de la serie.
fn tail_sum(series: &[i64], from_end: usize, count: usize) -> Option<i64> {
    let end = series.len().checked_sub(from_end)?;
    let start = end.checked_sub(count)?;
    Some(series.get(start..end)?.iter().sum())
}

/// Valor esperado de `horizon` meses después de la historia `series` (1 = el mes siguiente).
fn predict(method: Method, series: &[i64], horizon: usize) -> Option<f64> {
    // El mismo mes del año anterior: doce meses antes del que se estima.
    let last_year = (series.len() + horizon)
        .checked_sub(13)
        .and_then(|i| series.get(i))
        .map(|v| *v as f64);
    match method {
        Method::SameLastYear => last_year,
        Method::GrownLastYear => {
            let (recent, before) = (tail_sum(series, 0, 12)?, tail_sum(series, 12, 12)?);
            let factor = (before > 0).then(|| (recent as f64 / before as f64).clamp(0.5, 2.0))?;
            last_year.map(|v| v * factor)
        }
        Method::RecentAverage => tail_sum(series, 0, 3).map(|sum| sum as f64 / 3.0),
    }
}

/// Error promedio (en por ciento) de un método sobre los últimos meses, o `None` si no se puede probar.
fn backtest(method: Method, series: &[i64]) -> Option<f64> {
    let tests = BACKTEST_MONTHS.min(series.len().saturating_sub(12));
    let mut errors = Vec::new();
    for (t, actual) in series.iter().enumerate().skip(series.len() - tests) {
        let guess = predict(method, series.get(..t)?, 1)?;
        if *actual > 0 {
            errors.push((guess - *actual as f64).abs() / *actual as f64 * 100.0);
        }
    }
    (errors.len() >= 3).then(|| errors.iter().sum::<f64>() / errors.len() as f64)
}

fn next_month(ym: &str) -> String {
    let year: i32 = ym.get(..4).and_then(|y| y.parse().ok()).unwrap_or(0);
    let month: u32 = ym.get(5..7).and_then(|m| m.parse().ok()).unwrap_or(1);
    if month >= 12 {
        format!("{:04}-01", year + 1)
    } else {
        format!("{year:04}-{:02}", month + 1)
    }
}

pub fn forecast_analysis(conn: &Connection, now_ms: i64) -> Result<ForecastAnalysis> {
    let until = data_until(conn, now_ms)?;
    let keys = match until {
        Some(ms) => complete_month_keys(conn, ms)?,
        None => vec![],
    };
    let by_month = monthly(conn)?;
    let series: Vec<i64> = keys
        .iter()
        .map(|k| by_month.get(k).map_or(0, |t| t.cents))
        .collect();
    let mut out = ForecastAnalysis {
        history: history(&keys, &series),
        months: vec![],
        method: None,
        error_pct: None,
        backtest: vec![],
        notes: vec![],
    };
    if series.len() < MIN_MONTHS {
        out.notes.push(format!(
            "Se requieren al menos {MIN_MONTHS} meses completos de ventas para estimar los próximos meses; hay {}.",
            series.len()
        ));
        return Ok(out);
    }
    let results: Vec<(Method, f64)> = Method::ALL
        .iter()
        .filter_map(|m| backtest(*m, &series).map(|e| (*m, e)))
        .collect();
    let Some(best) = results.iter().min_by(|a, b| a.1.total_cmp(&b.1)).copied() else {
        out.notes
            .push("Ningún método pudo probarse con la historia disponible.".into());
        return Ok(out);
    };
    out.backtest = results
        .iter()
        .map(|(m, e)| BacktestResult {
            method: m.name().into(),
            error_pct: *e,
            chosen: *m == best.0,
        })
        .collect();
    out.method = Some(best.0.name().into());
    out.error_pct = Some(best.1);
    out.months = next_months(
        keys.last().map_or("", String::as_str),
        best.0,
        best.1,
        &series,
    );
    out.notes.push(
        "Es una estimación: supone que el año será similar a los anteriores y no considera cambios nuevos (precios, competencia, remodelaciones).".into(),
    );
    Ok(out)
}

/// Últimos meses completos, para dibujar junto a la estimación.
fn history(keys: &[String], series: &[i64]) -> Vec<HistoryPoint> {
    keys.iter()
        .zip(series)
        .skip(keys.len().saturating_sub(HISTORY_SHOWN))
        .map(|(month, cents)| HistoryPoint {
            month: month.clone(),
            label: month_label(month),
            cents: *cents,
        })
        .collect()
}

/// Los doce meses siguientes a `last`, con un rango de ± el error de la prueba.
fn next_months(last: &str, method: Method, error_pct: f64, series: &[i64]) -> Vec<ForecastMonth> {
    let spread = error_pct / 100.0;
    let mut month = last.to_string();
    let mut out = Vec::new();
    for horizon in 1..=HORIZON {
        month = next_month(&month);
        let Some(guess) = predict(method, series, horizon) else {
            break;
        };
        out.push(ForecastMonth {
            label: month_label(&month),
            month: month.clone(),
            cents: guess.round() as i64,
            low_cents: (guess * (1.0 - spread)).max(0.0).round() as i64,
            high_cents: (guess * (1.0 + spread)).round() as i64,
        });
    }
    out
}
