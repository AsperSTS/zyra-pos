//! Temporadas (T2.10 / T7.7): qué meses venden más o menos que un mes normal.
//!
//! Solo cuentan meses COMPLETOS (ni el mes en curso ni un primer mes que arrancó a mitad).
//! Cada mes del calendario se promedia entre las veces que aparece en la historia. El
//! índice de un mes es 100 × su promedio / el mes normal (175 = vende 75 % más).

use std::collections::BTreeMap;

use rusqlite::{params, Connection};
use serde::Serialize;
use ts_rs::TS;

use crate::error::Result;

const PEAK_INDEX: f64 = 130.0;
const LOW_INDEX: f64 = 70.0;
const MIN_MONTHS_FOR_FLAGS: usize = 6;
const MONTHS_ES: [&str; 12] = [
    "Enero",
    "Febrero",
    "Marzo",
    "Abril",
    "Mayo",
    "Junio",
    "Julio",
    "Agosto",
    "Septiembre",
    "Octubre",
    "Noviembre",
    "Diciembre",
];

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct MonthStat {
    pub month: u32,
    pub name: String,
    pub average_revenue_cents: Option<i64>,
    pub occurrences: usize,
    pub share_pct: Option<f64>,
    pub index: Option<f64>,
    /// `fuerte`, `flojo` o `normal`.
    pub kind: String,
    /// (categoría, % del mes); solo en meses fuertes.
    pub top_categories: Vec<(String, f64)>,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct SeasonProfile {
    pub months: Vec<MonthStat>,
    pub complete_months: usize,
    pub normal_month_cents: i64,
    pub notes: Vec<String>,
}

pub fn classify(index: f64) -> &'static str {
    if index >= PEAK_INDEX {
        "fuerte"
    } else if index <= LOW_INDEX {
        "flojo"
    } else {
        "normal"
    }
}

fn empty(month: u32) -> MonthStat {
    MonthStat {
        month,
        name: MONTHS_ES
            .get(month as usize - 1)
            .copied()
            .unwrap_or("")
            .to_string(),
        average_revenue_cents: None,
        occurrences: 0,
        share_pct: None,
        index: None,
        kind: "normal".into(),
        top_categories: vec![],
    }
}

fn next_month((y, m): (i32, u32)) -> (i32, u32) {
    if m == 12 {
        (y + 1, 1)
    } else {
        (y, m + 1)
    }
}

pub(super) fn key((y, m): (i32, u32)) -> String {
    format!("{y:04}-{m:02}")
}

fn parse_ym(text: &str) -> Option<(i32, u32)> {
    Some((text.get(..4)?.parse().ok()?, text.get(5..7)?.parse().ok()?))
}

/// Meses completos entre la primera venta y el mes anterior al actual.
pub(super) fn complete_months(conn: &Connection, now_ms: i64) -> Result<Vec<(i32, u32)>> {
    let first: Option<String> = conn.query_row(
        "SELECT strftime('%Y-%m-%d', MIN(created_at) / 1000, 'unixepoch', 'localtime') FROM sales",
        [],
        |r| r.get(0),
    )?;
    let current: String = conn.query_row(
        "SELECT strftime('%Y-%m', ?1 / 1000, 'unixepoch', 'localtime')",
        params![now_ms],
        |r| r.get(0),
    )?;
    let (Some(first), Some(current)) = (first, parse_ym(&current)) else {
        return Ok(vec![]);
    };
    let Some(mut ym) = parse_ym(&first) else {
        return Ok(vec![]);
    };
    let day: u32 = first.get(8..10).and_then(|d| d.parse().ok()).unwrap_or(1);
    if day > 7 {
        ym = next_month(ym); // el primer mes arrancó a mitad: no sirve para comparar
    }
    let mut out = Vec::new();
    while ym < current {
        out.push(ym);
        ym = next_month(ym);
    }
    Ok(out)
}

/// Ventas netas por mes "AAAA-MM": ventas vigentes menos devoluciones.
fn revenue_by_month(conn: &Connection) -> Result<BTreeMap<String, i64>> {
    let mut map = BTreeMap::new();
    for (sql, sign) in [
        ("SELECT strftime('%Y-%m', s.created_at / 1000, 'unixepoch', 'localtime'), SUM(s.total_cents)
          FROM sales s WHERE s.status = 'cerrada'
            AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id) GROUP BY 1", 1),
        ("SELECT strftime('%Y-%m', created_at / 1000, 'unixepoch', 'localtime'), SUM(amount_cents)
          FROM sale_refunds GROUP BY 1", -1),
    ] {
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        for row in rows {
            let (k, v) = row?;
            *map.entry(k).or_insert(0) += sign * v;
        }
    }
    Ok(map)
}

pub fn profile(conn: &Connection, now_ms: i64) -> Result<SeasonProfile> {
    let complete = complete_months(conn, now_ms)?;
    if complete.is_empty() {
        return Ok(SeasonProfile {
            months: (1..=12).map(empty).collect(),
            complete_months: 0,
            normal_month_cents: 0,
            notes: vec!["Todavía no hay un mes completo de ventas para comparar.".into()],
        });
    }
    let by_month = revenue_by_month(conn)?;
    let mut per_calendar: BTreeMap<u32, Vec<i64>> = BTreeMap::new();
    for ym in &complete {
        per_calendar
            .entry(ym.1)
            .or_default()
            .push(by_month.get(&key(*ym)).copied().unwrap_or(0));
    }
    let averages: BTreeMap<u32, f64> = per_calendar
        .iter()
        .map(|(m, v)| (*m, v.iter().sum::<i64>() as f64 / v.len() as f64))
        .collect();
    let normal = averages.values().sum::<f64>() / averages.len() as f64;
    let total_year: f64 = averages.values().sum();
    let flags_allowed = complete.len() >= MIN_MONTHS_FOR_FLAGS && normal > 0.0;

    let mut months = Vec::new();
    for m in 1..=12u32 {
        let Some(avg) = averages.get(&m) else {
            months.push(empty(m));
            continue;
        };
        let index = (normal > 0.0).then(|| avg / normal * 100.0);
        let kind = index.filter(|_| flags_allowed).map_or("normal", classify);
        let occurrences = per_calendar.get(&m).map_or(0, Vec::len);
        let tops = if kind == "fuerte" {
            top_categories(conn, &complete, m)?
        } else {
            vec![]
        };
        months.push(MonthStat {
            average_revenue_cents: Some(avg.round() as i64),
            occurrences,
            share_pct: (total_year > 0.0).then(|| avg / total_year * 100.0),
            index,
            kind: kind.into(),
            top_categories: tops,
            ..empty(m)
        });
    }
    Ok(SeasonProfile {
        notes: notes(complete.len(), &months, flags_allowed),
        months,
        complete_months: complete.len(),
        normal_month_cents: normal.round() as i64,
    })
}

fn notes(complete: usize, months: &[MonthStat], flags_allowed: bool) -> Vec<String> {
    let mut out = Vec::new();
    if complete < 12 {
        let meses = if complete == 1 {
            "1 mes completo".to_string()
        } else {
            format!("{complete} meses completos")
        };
        out.push(format!(
            "Solo hay {meses} de historia: todavía no se ven todas las temporadas."
        ));
    }
    if complete >= 12
        && months
            .iter()
            .any(|m| m.average_revenue_cents.is_some() && m.occurrences == 1)
    {
        out.push("Algunos meses se han visto una sola vez: una temporada vista una vez puede ser casualidad.".into());
    }
    if !flags_allowed {
        out.push(format!("Con menos de {MIN_MONTHS_FOR_FLAGS} meses de historia no se marcan temporadas fuertes ni flojas."));
    }
    out
}

fn top_categories(
    conn: &Connection,
    complete: &[(i32, u32)],
    month: u32,
) -> Result<Vec<(String, f64)>> {
    let keys: Vec<String> = complete
        .iter()
        .filter(|ym| ym.1 == month)
        .map(|ym| key(*ym))
        .collect();
    let mut totals: BTreeMap<String, i64> = BTreeMap::new();
    let mut stmt = conn.prepare(
        "SELECT COALESCE(NULLIF(p.category, ''), 'SIN CATEGORÍA'), SUM(i.subtotal_cents)
         FROM sale_items i JOIN sales s ON s.id = i.sale_id LEFT JOIN products p ON p.id = i.product_id
         WHERE s.status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)
           AND strftime('%Y-%m', s.created_at / 1000, 'unixepoch', 'localtime') = ?1
         GROUP BY 1",
    )?;
    for k in &keys {
        let rows = stmt.query_map(params![k], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        })?;
        for row in rows {
            let (name, v) = row?;
            *totals.entry(name).or_insert(0) += v;
        }
    }
    let whole: i64 = totals.values().sum();
    if whole <= 0 {
        return Ok(vec![]);
    }
    let mut ranked: Vec<(String, i64)> = totals.into_iter().collect();
    ranked.sort_by_key(|(_, v)| std::cmp::Reverse(*v));
    Ok(ranked
        .into_iter()
        .take(3)
        .map(|(n, v)| (n, v as f64 / whole as f64 * 100.0))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::notes;

    #[test]
    fn la_nota_de_historia_usa_singular_y_plural() {
        let uno = notes(1, &[], false).join(" ");
        assert!(uno.contains("Solo hay 1 mes completo de historia"), "{uno}");
        let tres = notes(3, &[], false).join(" ");
        assert!(
            tres.contains("Solo hay 3 meses completos de historia"),
            "{tres}"
        );
        let cero = notes(0, &[], false).join(" ");
        assert!(
            cero.contains("Solo hay 0 meses completos de historia"),
            "{cero}"
        );
    }
}
