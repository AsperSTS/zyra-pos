//! Consultas de gastos del negocio (T2.7).

use rusqlite::{params, Connection};
use serde_json::{json, Value};

use crate::error::Result;

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn days_in_month(year: i32, month: u32) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

pub fn ymd_to_unix_ms(year: i32, month: u32, day: u32) -> i64 {
    let mut days: i64 = 0;
    if year >= 1970 {
        for y in 1970..year {
            days += if is_leap_year(y) { 366 } else { 365 };
        }
    } else {
        for y in year..1970 {
            days -= if is_leap_year(y) { 366 } else { 365 };
        }
    }
    for m in 1..month {
        days += days_in_month(year, m);
    }
    days += (day as i64) - 1;
    days * 86_400_000
}

pub fn list_expenses(
    conn: &Connection,
    from_ms: Option<i64>,
    to_ms: Option<i64>,
    category: Option<&str>,
    limit: i64,
) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT e.id, e.category, e.amount_cents, e.description, COALESCE(e.recipient, ''),
                CASE WHEN ev.expense_id IS NOT NULL OR e.voided = 1 THEN 1 ELSE 0 END AS voided,
                COALESCE(ev.reason, e.void_reason), e.created_at, e.device_id
         FROM expenses e
         LEFT JOIN expense_voids ev ON ev.expense_id = e.id
         WHERE ev.expense_id IS NULL AND e.voided = 0
           AND (?1 IS NULL OR e.created_at >= ?1)
           AND (?2 IS NULL OR e.created_at < ?2)
           AND (?3 IS NULL OR e.category = ?3)
         ORDER BY e.created_at DESC
         LIMIT ?4",
    )?;

    let rows = stmt.query_map(params![from_ms, to_ms, category, limit], |row| {
        Ok(json!({
            "id": row.get::<_, String>(0)?,
            "category": row.get::<_, String>(1)?,
            "amount_cents": row.get::<_, i64>(2)?,
            "amountCents": row.get::<_, i64>(2)?,
            "description": row.get::<_, String>(3)?,
            "recipient": row.get::<_, String>(4)?,
            "voided": row.get::<_, i64>(5)? != 0,
            "void_reason": row.get::<_, String>(6)?,
            "created_at": row.get::<_, i64>(7)?,
            "createdAt": row.get::<_, i64>(7)?,
            "device_id": row.get::<_, String>(8)?,
        }))
    })?;

    Ok(rows.collect::<rusqlite::Result<Vec<Value>>>()?)
}

pub fn totals_by_category(conn: &Connection, from_ms: i64, to_ms: i64) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT e.category, SUM(e.amount_cents) AS total_cents, COUNT(e.id) AS count
         FROM expenses e
         WHERE e.voided = 0
           AND NOT EXISTS (SELECT 1 FROM expense_voids ev WHERE ev.expense_id = e.id)
           AND e.created_at >= ?1 AND e.created_at < ?2
         GROUP BY e.category
         ORDER BY total_cents DESC",
    )?;

    let rows = stmt.query_map(params![from_ms, to_ms], |row| {
        Ok(json!({
            "category": row.get::<_, String>(0)?,
            "total_cents": row.get::<_, i64>(1)?,
            "totalCents": row.get::<_, i64>(1)?,
            "count": row.get::<_, i64>(2)?,
        }))
    })?;

    Ok(rows.collect::<rusqlite::Result<Vec<Value>>>()?)
}

/// Inicio del mes y del siguiente, y del anterior: (anterior, actual, siguiente).
fn month_bounds(year: i32, month: u32) -> (i64, i64, i64) {
    let (next_y, next_m) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let (prev_y, prev_m) = if month == 1 {
        (year - 1, 12)
    } else {
        (year, month - 1)
    };
    (
        ymd_to_unix_ms(prev_y, prev_m, 1),
        ymd_to_unix_ms(year, month, 1),
        ymd_to_unix_ms(next_y, next_m, 1),
    )
}

/// Gasto vigente (sin anular) entre dos instantes.
fn expenses_total_between(conn: &Connection, from_ms: i64, to_ms: i64) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(e.amount_cents), 0) FROM expenses e
         WHERE e.voided = 0
           AND NOT EXISTS (SELECT 1 FROM expense_voids ev WHERE ev.expense_id = e.id)
           AND e.created_at >= ?1 AND e.created_at < ?2",
        params![from_ms, to_ms],
        |r| r.get(0),
    )?)
}

/// Agrega a cada categoría su porcentaje del total del mes.
fn with_shares(by_cat: Vec<Value>, total_cents: i64) -> Vec<Value> {
    by_cat
        .into_iter()
        .map(|mut cat| {
            let cat_total = cat["totalCents"].as_i64().unwrap_or(0);
            let share_pct = if total_cents > 0 {
                (cat_total as f64 / total_cents as f64) * 100.0
            } else {
                0.0
            };
            cat["sharePct"] = json!(share_pct);
            cat["share_pct"] = json!(share_pct);
            cat
        })
        .collect()
}

pub fn month_summary(conn: &Connection, year: i32, month: u32) -> Result<Value> {
    let (start_prev, start_curr, end_curr) = month_bounds(year, month);
    let by_cat = totals_by_category(conn, start_curr, end_curr)?;

    let total_cents: i64 = by_cat
        .iter()
        .map(|c| c["totalCents"].as_i64().unwrap_or(0))
        .sum();
    let count: i64 = by_cat
        .iter()
        .map(|c| c["count"].as_i64().unwrap_or(0))
        .sum();
    let previous_total_cents = expenses_total_between(conn, start_prev, start_curr)?;
    let biggest_category = by_cat
        .first()
        .and_then(|c| c["category"].as_str())
        .unwrap_or("")
        .to_string();
    let change_pct = (previous_total_cents > 0).then(|| {
        ((total_cents - previous_total_cents) as f64 / previous_total_cents as f64) * 100.0
    });
    let categories_with_share = with_shares(by_cat, total_cents);

    Ok(json!({
        "year": year,
        "month": month,
        "totalCents": total_cents,
        "total_cents": total_cents,
        "previousTotalCents": previous_total_cents,
        "previous_total_cents": previous_total_cents,
        "count": count,
        "changePct": change_pct,
        "change_pct": change_pct,
        "biggestCategory": biggest_category,
        "biggest_category": biggest_category,
        "byCategory": categories_with_share,
        "by_category": categories_with_share,
    }))
}
