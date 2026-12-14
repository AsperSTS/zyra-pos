//! Piezas del dashboard: series, categorías, ranking, pagos y alertas.

use rusqlite::{params, Connection};

use super::dashboard::{
    CategoryShare, DashboardAlert, PaymentShare, Period, PeriodWindow, ProductRank, SeriesPoint,
    LIVE,
};
use crate::error::Result;

const MAX_CATEGORIES: usize = 4;
const OPEN_HOUR: i64 = 8;
const CLOSE_HOUR: i64 = 21;
const MONTHS: [&str; 12] = [
    "Ene", "Feb", "Mar", "Abr", "May", "Jun", "Jul", "Ago", "Sep", "Oct", "Nov", "Dic",
];
const DAYS: [&str; 7] = ["Lun", "Mar", "Mié", "Jue", "Vie", "Sáb", "Dom"];

/// (clave de agrupación, ingresos) por hora, día o mes locales.
fn grouped(conn: &Connection, fmt: &str, w: &PeriodWindow) -> Result<Vec<(String, i64)>> {
    let sql = format!(
        "SELECT strftime('{fmt}', s.created_at / 1000, 'unixepoch', 'localtime'), SUM(s.total_cents)
         FROM sales s WHERE {LIVE} AND s.created_at >= ?1 AND s.created_at < ?2 GROUP BY 1"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![w.start, w.end], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn value_of(rows: &[(String, i64)], key: &str) -> i64 {
    rows.iter().find(|(k, _)| k == key).map_or(0, |(_, v)| *v)
}

fn local_part(conn: &Connection, ms: i64, fmt: &str) -> Result<String> {
    let sql = format!("SELECT strftime('{fmt}', ?1 / 1000, 'unixepoch', 'localtime')");
    Ok(conn.query_row(&sql, params![ms], |r| r.get(0))?)
}

pub(super) fn series(
    conn: &Connection,
    p: Period,
    w: &PeriodWindow,
    now_ms: i64,
) -> Result<Vec<SeriesPoint>> {
    let point = |label: String, value_cents: i64, is_current: bool| SeriesPoint {
        label,
        value_cents,
        is_current,
    };
    match p {
        Period::Today => {
            let rows = grouped(conn, "%H", w)?;
            let now_h: i64 = local_part(conn, now_ms, "%H")?.parse().unwrap_or(0);
            let with_sales = rows.iter().filter_map(|(k, _)| k.parse::<i64>().ok());
            let first = with_sales.clone().fold(OPEN_HOUR, i64::min);
            let last = with_sales.fold(CLOSE_HOUR.max(now_h), i64::max);
            Ok((first..=last)
                .map(|h| {
                    point(
                        format!("{h}h"),
                        value_of(&rows, &format!("{h:02}")),
                        h == now_h,
                    )
                })
                .collect())
        }
        Period::Year => {
            let rows = grouped(conn, "%m", w)?;
            let now_m: usize = local_part(conn, now_ms, "%m")?.parse().unwrap_or(1);
            Ok(MONTHS
                .iter()
                .enumerate()
                .map(|(i, name)| {
                    point(
                        name.to_string(),
                        value_of(&rows, &format!("{:02}", i + 1)),
                        i + 1 == now_m,
                    )
                })
                .collect())
        }
        Period::Week | Period::Month => daily_series(conn, p, w, now_ms),
    }
}

fn daily_series(
    conn: &Connection,
    p: Period,
    w: &PeriodWindow,
    now_ms: i64,
) -> Result<Vec<SeriesPoint>> {
    let rows = grouped(conn, "%Y-%m-%d", w)?;
    let today = local_part(conn, now_ms, "%Y-%m-%d")?;
    let days = if p == Period::Week { 7 } else { 31 };
    let mut out = Vec::new();
    for i in 0..days {
        let sql = "SELECT strftime('%Y-%m-%d', ?1 / 1000, 'unixepoch', 'localtime', ?2),
                          CAST(strftime('%w', ?1 / 1000, 'unixepoch', 'localtime', ?2) AS INTEGER)";
        let (day, wd): (String, i64) =
            conn.query_row(sql, params![w.start, format!("+{i} days")], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
        let wd = usize::try_from(wd).unwrap_or(0);
        if p == Period::Month && day.get(..7) != today.get(..7) {
            break;
        }
        let label = if p == Period::Week {
            DAYS.get((wd + 6) % 7).copied().unwrap_or("").to_string()
        } else {
            day.get(8..)
                .unwrap_or("")
                .trim_start_matches('0')
                .to_string()
        };
        out.push(SeriesPoint {
            label,
            value_cents: value_of(&rows, &day),
            is_current: day == today,
        });
    }
    Ok(out)
}

pub(super) fn busiest_hour(conn: &Connection, w: &PeriodWindow) -> Result<Option<String>> {
    let rows = grouped(conn, "%H", w)?;
    Ok(rows
        .into_iter()
        .filter(|(_, v)| *v > 0)
        .max_by_key(|(h, v)| (*v, std::cmp::Reverse(h.clone())))
        .map(|(h, _)| format!("{h}:00")))
}

pub(super) fn categories(conn: &Connection, w: &PeriodWindow) -> Result<Vec<CategoryShare>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT COALESCE(NULLIF(p.category, ''), 'Sin categoría'), SUM(i.subtotal_cents)
         FROM sale_items i JOIN sales s ON s.id = i.sale_id
         LEFT JOIN products p ON p.id = i.product_id
         WHERE {LIVE} AND s.created_at >= ?1 AND s.created_at < ?2
         GROUP BY 1 ORDER BY 2 DESC"
    ))?;
    let rows: Vec<(String, i64)> = stmt
        .query_map(params![w.start, w.end], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let total: i64 = rows.iter().map(|(_, v)| v).sum();
    let share = |v: i64| {
        if total > 0 {
            v as f64 / total as f64 * 100.0
        } else {
            0.0
        }
    };
    let mut out: Vec<CategoryShare> = rows
        .iter()
        .take(MAX_CATEGORIES)
        .map(|(n, v)| CategoryShare {
            name: n.clone(),
            revenue_cents: *v,
            share_pct: share(*v),
        })
        .collect();
    let rest: i64 = rows.iter().skip(MAX_CATEGORIES).map(|(_, v)| v).sum();
    if rest > 0 {
        out.push(CategoryShare {
            name: "Otras".into(),
            revenue_cents: rest,
            share_pct: share(rest),
        });
    }
    Ok(out)
}

pub(super) fn top_products(
    conn: &Connection,
    w: &PeriodWindow,
    can_see_profit: bool,
) -> Result<Vec<ProductRank>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT i.product_id, i.name, SUM(i.qty_milli), SUM(i.subtotal_cents),
                SUM(CASE WHEN i.unit_cost_cents IS NOT NULL
                    THEN i.subtotal_cents - (i.unit_cost_cents * i.qty_milli + 500) / 1000 ELSE 0 END)
         FROM sale_items i JOIN sales s ON s.id = i.sale_id
         WHERE {LIVE} AND s.created_at >= ?1 AND s.created_at < ?2
         GROUP BY i.product_id, i.name ORDER BY 4 DESC LIMIT 5"
    ))?;
    let rows = stmt.query_map(params![w.start, w.end], |r| {
        Ok(ProductRank {
            product_id: r.get(0)?,
            name: r.get(1)?,
            qty_milli: r.get(2)?,
            revenue_cents: r.get(3)?,
            profit_cents: can_see_profit.then(|| r.get(4)).transpose()?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(super) fn payments(conn: &Connection, w: &PeriodWindow) -> Result<Vec<PaymentShare>> {
    let mut stmt = conn.prepare(&format!(
        // El efectivo se guarda como lo recibido en mano; lo cobrado es eso menos el cambio,
        // igual que el esperado de caja (B29), y se descuentan las devoluciones del periodo.
        "SELECT method, SUM(amount) FROM (
             SELECT p.method AS method,
                    SUM(p.amount_cents)
                      - CASE WHEN p.method = 'efectivo' THEN s.change_cents ELSE 0 END AS amount
             FROM sale_payments p JOIN sales s ON s.id = p.sale_id
             WHERE {LIVE} AND s.created_at >= ?1 AND s.created_at < ?2
             GROUP BY p.sale_id, p.method
             UNION ALL
             SELECT sr.method AS method, -sr.amount_cents AS amount
             FROM sale_refunds sr
             WHERE sr.created_at >= ?1 AND sr.created_at < ?2
         ) GROUP BY method ORDER BY 2 DESC"
    ))?;
    let rows: Vec<(String, i64)> = stmt
        .query_map(params![w.start, w.end], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let total: i64 = rows.iter().map(|(_, v)| v).sum();
    Ok(rows
        .into_iter()
        .map(|(method, total_cents)| PaymentShare {
            share_pct: if total > 0 {
                total_cents as f64 / total as f64 * 100.0
            } else {
                0.0
            },
            method,
            total_cents,
        })
        .collect())
}

pub(super) fn alerts(conn: &Connection) -> Result<Vec<DashboardAlert>> {
    let low: i64 = conn.query_row(
        "SELECT COUNT(*) FROM products p
         WHERE p.active = 1 AND p.stock_min_milli > 0
           AND (SELECT COALESCE(SUM(delta_milli), 0) FROM stock_moves m WHERE m.product_id = p.id) <= p.stock_min_milli",
        [],
        |r| r.get(0),
    )?;
    let mut out = Vec::new();
    if low > 0 {
        out.push(DashboardAlert {
            key: "low_stock".into(),
            severity: "atencion".into(),
            title: if low == 1 {
                "1 producto con poco inventario".to_string()
            } else {
                format!("{low} productos con poco inventario")
            },
            detail: "Revise qué productos conviene surtir.".into(),
        });
    }
    Ok(out)
}
