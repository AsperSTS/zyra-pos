//! Piezas compartidas por los análisis.

use std::collections::BTreeMap;

use rusqlite::Connection;

use super::super::dashboard::LIVE;
use super::super::seasons;
use crate::error::Result;

const MONTHS_SHORT: [&str; 12] = [
    "Ene", "Feb", "Mar", "Abr", "May", "Jun", "Jul", "Ago", "Sep", "Oct", "Nov", "Dic",
];

/// «2026-04» → «Abr 2026».
pub(super) fn month_label(ym: &str) -> String {
    let month: usize = ym.get(5..7).and_then(|m| m.parse().ok()).unwrap_or(0);
    match MONTHS_SHORT.get(month.wrapping_sub(1)) {
        Some(name) => format!("{name} {}", ym.get(..4).unwrap_or("")),
        None => ym.to_string(),
    }
}

/// Mismo mes un año antes: «2026-04» → «2025-04».
pub(super) fn year_before(ym: &str) -> Option<String> {
    let year: i32 = ym.get(..4)?.parse().ok()?;
    Some(format!("{:04}{}", year - 1, ym.get(4..)?))
}

#[derive(Default, Clone, Copy)]
pub(super) struct MonthTotals {
    pub cents: i64,
    pub tickets: i64,
}

/// Ventas netas por mes «AAAA-MM»: ventas vigentes menos devoluciones, y número de tickets.
pub(super) fn monthly(conn: &Connection) -> Result<BTreeMap<String, MonthTotals>> {
    let mut map: BTreeMap<String, MonthTotals> = BTreeMap::new();
    let mut stmt = conn.prepare(&format!(
        "SELECT strftime('%Y-%m', s.created_at / 1000, 'unixepoch', 'localtime'),
                SUM(s.total_cents), COUNT(*)
         FROM sales s WHERE {LIVE} GROUP BY 1"
    ))?;
    for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?)))? {
        let (month, cents, tickets): (String, i64, i64) = row?;
        let entry = map.entry(month).or_default();
        entry.cents += cents;
        entry.tickets += tickets;
    }
    let mut stmt = conn.prepare(
        "SELECT strftime('%Y-%m', created_at / 1000, 'unixepoch', 'localtime'), SUM(amount_cents)
         FROM sale_refunds GROUP BY 1",
    )?;
    for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (month, cents) = row?;
        map.entry(month).or_default().cents -= cents;
    }
    Ok(map)
}

/// Última venta vigente, sin pasar de `now_ms`: hasta ahí llegan los datos.
pub(super) fn data_until(conn: &Connection, now_ms: i64) -> Result<Option<i64>> {
    let last: Option<i64> = conn.query_row(
        &format!("SELECT MAX(s.created_at) FROM sales s WHERE {LIVE}"),
        [],
        |r| r.get(0),
    )?;
    Ok(last.map(|ms| ms.min(now_ms)))
}

/// Meses completos «AAAA-MM» de la historia, contados hasta `until_ms`.
pub(super) fn complete_month_keys(conn: &Connection, until_ms: i64) -> Result<Vec<String>> {
    Ok(seasons::complete_months(conn, until_ms)?
        .into_iter()
        .map(seasons::key)
        .collect())
}

/// Mes local «AAAA-MM» de un instante.
pub(super) fn month_of(conn: &Connection, ms: i64) -> Result<String> {
    Ok(conn.query_row(
        "SELECT strftime('%Y-%m', ?1 / 1000, 'unixepoch', 'localtime')",
        [ms],
        |r| r.get(0),
    )?)
}
