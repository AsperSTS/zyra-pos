//! Insights del negocio (T2.10 / T7.7): conclusiones accionables, no solo números.
//!
//! Se ordenan por severidad y luego por dinero en juego. Un generador que falla no
//! tumba a los demás. Requiere el permiso `ver_insights` (lo revisa quien llama).

use rusqlite::Connection;
use serde::Serialize;
use ts_rs::TS;

use super::insights_more::{
    best_and_worst_day, expenses_vs_profit, out_of_stock_bestsellers, rising_costs, top_earner,
};
use crate::error::Result;

const DAY_MS: i64 = 86_400_000;
pub(super) const DAYS_ES: [&str; 7] = [
    "domingo",
    "lunes",
    "martes",
    "miércoles",
    "jueves",
    "viernes",
    "sábado",
];

pub const SEVERITY_GOOD: &str = "bueno";
pub const SEVERITY_INFO: &str = "info";
pub const SEVERITY_WARNING: &str = "atencion";
pub const SEVERITY_CRITICAL: &str = "urgente";

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Insight {
    pub title: String,
    pub detail: String,
    pub action: String,
    pub severity: String,
    pub icon: String,
    /// Centavos en juego; ordena la lista.
    pub impact_cents: i64,
}

pub(super) fn insight(sev: &str, icon: &str, impact: i64, text: (String, String, &str)) -> Insight {
    Insight {
        title: text.0,
        detail: text.1,
        action: text.2.to_string(),
        severity: sev.to_string(),
        icon: icon.to_string(),
        impact_cents: impact,
    }
}

/// "$1,234.56" a partir de centavos.
pub fn fmt_money(cents: i64) -> String {
    let abs = cents.unsigned_abs();
    let pesos = (abs / 100).to_string();
    let mut grouped = String::new();
    for (i, c) in pesos.chars().enumerate() {
        if i > 0 && (pesos.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(c);
    }
    format!(
        "{}${grouped}.{:02}",
        if cents < 0 { "-" } else { "" },
        abs % 100
    )
}

/// "1 cliente" / "3 clientes".
pub fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

pub(super) fn names(rows: &[(String, i64)], n: usize) -> String {
    rows.iter()
        .take(n)
        .map(|(name, _)| name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

pub(super) fn pairs(
    conn: &Connection,
    sql: &str,
    args: &[&dyn rusqlite::ToSql],
) -> Result<Vec<(String, i64)>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(args, |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

type Generator = fn(&Connection, i64, i64) -> Result<Vec<Insight>>;

pub(super) const LIVE_SALES: &str = "s.status = 'cerrada'
    AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)";

/// Todos los insights de los últimos `days` días, del más grave y costoso al menos.
pub fn all_insights(conn: &Connection, days: i64, now_ms: i64) -> Result<Vec<Insight>> {
    let since = now_ms - days * DAY_MS;
    let generators: [Generator; 8] = [
        dead_stock,
        negative_margin,
        credits_overdue,
        best_and_worst_day,
        expenses_vs_profit,
        out_of_stock_bestsellers,
        rising_costs,
        top_earner,
    ];
    let mut out = Vec::new();
    for generate in generators {
        // Un insight roto no debe tumbar la pantalla.
        if let Ok(found) = generate(conn, since, now_ms) {
            out.extend(found);
        }
    }
    let rank = |s: &str| match s {
        SEVERITY_CRITICAL => 0,
        SEVERITY_WARNING => 1,
        SEVERITY_INFO => 2,
        _ => 3,
    };
    out.sort_by_key(|i| (rank(&i.severity), std::cmp::Reverse(i.impact_cents)));
    Ok(out)
}

fn dead_stock(conn: &Connection, since: i64, now: i64) -> Result<Vec<Insight>> {
    let frozen = pairs(
        conn,
        &format!(
            "SELECT p.name, CAST(p.cost_cents * st.stock / 1000.0 + 0.5 AS INTEGER)
             FROM products p
             JOIN (SELECT product_id, SUM(delta_milli) AS stock FROM stock_moves GROUP BY product_id) st
               ON st.product_id = p.id
             WHERE p.active = 1 AND st.stock > 0 AND COALESCE(p.cost_cents, 0) > 0
               AND NOT EXISTS (SELECT 1 FROM sale_items i JOIN sales s ON s.id = i.sale_id
                               WHERE i.product_id = p.id AND {LIVE_SALES}
                                 AND s.created_at >= ?1 AND s.created_at < ?2)
             ORDER BY 2 DESC"
        ),
        &[&since, &now],
    )?;
    let total: i64 = frozen.iter().map(|(_, v)| v).sum();
    if total < 10_000 {
        return Ok(vec![]);
    }
    let sev = if total > 100_000 {
        SEVERITY_WARNING
    } else {
        SEVERITY_INFO
    };
    Ok(vec![insight(
        sev,
        "hielo",
        total,
        (
            format!("{} inmovilizados en mercancía sin ventas", fmt_money(total)),
            format!(
                "{} tenido una sola venta en el período. Los que más dinero inmovilizan: {}.",
                plural(frozen.len(), "producto no ha", "productos no han"),
                names(&frozen, 3)
            ),
            "Ponlos en oferta o déjalos de resurtir para liberar ese dinero.",
        ),
    )])
}

fn negative_margin(conn: &Connection, _since: i64, _now: i64) -> Result<Vec<Insight>> {
    let losers = pairs(
        conn,
        "SELECT name, cost_cents - price_cents FROM products
         WHERE active = 1 AND COALESCE(cost_cents, 0) > 0 AND price_cents <= cost_cents
         ORDER BY 2 DESC",
        &[],
    )?;
    if losers.is_empty() {
        return Ok(vec![]);
    }
    let impact: i64 = losers.iter().map(|(_, d)| d).sum::<i64>() * 10;
    Ok(vec![insight(SEVERITY_CRITICAL, "baja", impact, (
        format!("{} con pérdida", plural(losers.len(), "producto se vende", "productos se venden")),
        format!(
            "El precio de venta es menor o igual al costo en: {}. Cada pieza vendida genera pérdida.",
            names(&losers, 3)
        ),
        "Aumente el precio o verifique que el costo capturado sea correcto.",
    ))])
}

fn credits_overdue(conn: &Connection, _since: i64, now: i64) -> Result<Vec<Insight>> {
    let old = pairs(
        conn,
        "SELECT cust.name,
                c.principal_cents
                - COALESCE((SELECT SUM(p.amount_cents) FROM credit_payments p WHERE p.credit_id = c.credit_id), 0)
                - COALESCE((SELECT SUM(a.delta_cents) FROM credit_adjustments a WHERE a.credit_id = c.credit_id), 0) AS pending
         FROM credits c JOIN customers cust ON cust.id = c.customer_id
         WHERE c.created_at < ?1 AND pending > 0
         ORDER BY pending DESC",
        &[&(now - 30 * DAY_MS)],
    )?;
    let total: i64 = old.iter().map(|(_, v)| v).sum();
    if total <= 0 {
        return Ok(vec![]);
    }
    let worst = old
        .iter()
        .take(3)
        .map(|(n, v)| format!("{n} ({})", fmt_money(*v)))
        .collect::<Vec<_>>()
        .join(", ");
    let sev = if total > 50_000 {
        SEVERITY_CRITICAL
    } else {
        SEVERITY_WARNING
    };
    Ok(vec![insight(sev, "fiado", total, (
        format!("{} en fiados con más de un mes", fmt_money(total)),
        format!("{} desde hace más de 30 días: {worst}.", plural(old.len(), "cliente debe", "clientes deben")),
        "Contacte a los clientes con saldo pendiente: la probabilidad de cobro disminuye con el tiempo.",
    ))])
}
