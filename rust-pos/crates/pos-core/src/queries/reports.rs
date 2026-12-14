//! Reportes básicos, comparativa y exportación CSV (T2.8, R19, R35).

use rusqlite::{params, Connection};
use serde_json::{json, Value};

use super::cash::cash_status;
use super::catalog::list_products;
use super::customers::list_customers;
use super::sales::{list_sales, PAYMENT_METHOD_SQL};
use crate::error::Result;

fn fmt_pesos(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.abs();
    format!("{}{}.{:02}", sign, abs / 100, abs % 100)
}

fn payment_method_label(method: &str) -> &'static str {
    match method {
        "efectivo" => "Efectivo",
        "tarjeta" => "Tarjeta",
        "transferencia" => "Transferencia",
        "fiado" => "Fiado",
        "anticipo" => "Anticipo",
        "mixto" => "Pago mixto",
        _ => "Otro",
    }
}

/// Un campo de texto listo para CSV: con comillas si trae coma, comilla o salto de línea, y
/// con apóstrofo al inicio si Excel lo tomaría como fórmula (un nombre de cliente "=…").
fn csv_field(text: &str) -> String {
    let body = if text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{text}")
    } else {
        text.to_string()
    };
    if body.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", body.replace('"', "\"\""))
    } else {
        body
    }
}

pub fn export_sales_csv(conn: &Connection, from: i64, to: i64) -> Result<(usize, String)> {
    let mut stmt = conn.prepare(&format!(
        "SELECT s.folio,
                strftime('%Y-%m-%d', s.created_at / 1000, 'unixepoch', 'localtime') AS fecha,
                strftime('%H:%M', s.created_at / 1000, 'unixepoch', 'localtime') AS hora,
                COALESCE(c.name, 'Público general') AS cliente,
                {PAYMENT_METHOD_SQL},
                (SELECT COUNT(*) FROM sale_items i WHERE i.sale_id = s.id) AS articulos,
                s.total_cents,
                COALESCE((SELECT SUM((i.unit_cost_cents * i.qty_milli + 500) / 1000)
                          FROM sale_items i WHERE i.sale_id = s.id AND i.unit_cost_cents IS NOT NULL), 0) AS costo_cents
         FROM sales s
         LEFT JOIN customers c ON c.id = s.customer_id
         WHERE s.status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)
           AND s.created_at BETWEEN ?1 AND ?2
         ORDER BY s.created_at DESC"
    ))?;

    let mut csv = String::from("\u{feff}"); // UTF-8 BOM para compatibilidad con Excel
    csv.push_str("Folio,Fecha,Hora,Cliente,Forma de pago,Artículos,Total,Costo,Utilidad\r\n");

    let mut count = 0usize;
    let rows = stmt.query_map(params![from, to], |row| {
        let folio: String = row.get(0)?;
        let fecha: String = row.get(1)?;
        let hora: String = row.get(2)?;
        let cliente: String = row.get(3)?;
        let metodo: String = row.get(4)?;
        let articulos: i64 = row.get(5)?;
        let total: i64 = row.get(6)?;
        let costo: i64 = row.get(7)?;
        let utilidad = total - costo;

        Ok(format!(
            "{},{},{},{},{},{},{},{},{}\r\n",
            csv_field(&folio),
            fecha,
            hora,
            csv_field(&cliente),
            payment_method_label(&metodo),
            articulos,
            fmt_pesos(total),
            fmt_pesos(costo),
            fmt_pesos(utilidad)
        ))
    })?;

    for row in rows {
        csv.push_str(&row?);
        count += 1;
    }

    Ok((count, csv))
}

/// Ventas del periodo: (cuántas, total, descuentos, pagado). Las canceladas no cuentan.
fn sales_totals(conn: &Connection, from: i64, to: i64) -> Result<(i64, i64, i64, i64)> {
    Ok(conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(total_cents), 0), COALESCE(SUM(discount_cents), 0),
                COALESCE(SUM(paid_cents), 0)
         FROM sales s
         WHERE s.status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)
           AND s.created_at BETWEEN ?1 AND ?2",
        params![from, to],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?)
}

/// Devoluciones del periodo: (dinero devuelto, costo de lo devuelto).
fn refunds_in(conn: &Connection, from: i64, to: i64) -> Result<(i64, i64)> {
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(sr.amount_cents), 0),
                COALESCE((SELECT SUM((rfl.qty_milli * si.unit_cost_cents + 500) / 1000)
                          FROM sale_refund_lines rfl
                          JOIN sale_refunds sr2 ON sr2.refund_id = rfl.refund_id
                          JOIN sale_items si ON si.id = rfl.sale_item_id
                          WHERE sr2.created_at BETWEEN ?1 AND ?2
                            AND si.unit_cost_cents IS NOT NULL), 0)
         FROM sale_refunds sr
         WHERE sr.created_at BETWEEN ?1 AND ?2",
        params![from, to],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?)
}

/// Utilidad bruta de las ventas del periodo con costo conocido (costo congelado, R19).
fn gross_profit_in(conn: &Connection, from: i64, to: i64) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(i.subtotal_cents - (i.unit_cost_cents * i.qty_milli + 500) / 1000), 0)
         FROM sale_items i JOIN sales s ON s.id = i.sale_id
         WHERE s.status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)
           AND s.created_at BETWEEN ?1 AND ?2
           AND i.unit_cost_cents IS NOT NULL",
        params![from, to],
        |row| row.get(0),
    )?)
}

fn expenses_in(conn: &Connection, from: i64, to: i64) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(amount_cents), 0) FROM expenses
         WHERE voided = 0 AND created_at BETWEEN ?1 AND ?2",
        params![from, to],
        |row| row.get(0),
    )?)
}

/// Ventas del periodo anterior de igual duración, para comparar.
fn previous_period_total(conn: &Connection, from: i64, to: i64) -> Result<i64> {
    let duration = to - from;
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(total_cents), 0)
         FROM sales s
         WHERE s.status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)
           AND s.created_at >= ?1 AND s.created_at < ?2",
        params![from - duration, from],
        |row| row.get(0),
    )?)
}

pub fn report(conn: &Connection, from: i64, to: i64) -> Result<Value> {
    let (count, gross_total, discount, paid) = sales_totals(conn, from, to)?;
    let (refund_total, refund_cost) = refunds_in(conn, from, to)?;
    let gross_profit = gross_profit_in(conn, from, to)?;
    let expenses = expenses_in(conn, from, to)?;

    let net_revenue = gross_total - refund_total;
    let net_profit = (gross_profit - (refund_total - refund_cost)).max(0);
    let margin_pct = (net_revenue > 0).then(|| (net_profit as f64 / net_revenue as f64) * 100.0);

    let prev_total = previous_period_total(conn, from, to)?;
    let change_pct =
        (prev_total > 0).then(|| ((net_revenue - prev_total) as f64 / prev_total as f64) * 100.0);

    Ok(json!({
        "tickets": count,
        "total_cents": net_revenue,
        "gross_revenue_cents": gross_total,
        "refunds_cents": refund_total,
        "discount_cents": discount,
        "paid_cents": paid,
        "profit_cents": net_profit,
        "margin_pct": margin_pct,
        "expenses_cents": expenses,
        "net_cents": net_profit - expenses,
        "average_ticket_cents": if count > 0 { net_revenue / count } else { 0 },
        "previous_total_cents": prev_total,
        "change_pct": change_pct,
        "top_products": query_top_products(conn, from, to)?,
        "by_method": query_by_method(conn, from, to)?,
        "by_day": query_by_day(conn, from, to)?,
    }))
}

fn query_top_products(conn: &Connection, from: i64, to: i64) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT i.product_id, i.name, SUM(i.qty_milli), SUM(i.subtotal_cents)
         FROM sale_items i JOIN sales s ON s.id = i.sale_id
         WHERE s.status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)
           AND s.created_at BETWEEN ?1 AND ?2
         GROUP BY i.product_id, i.name
         ORDER BY SUM(i.subtotal_cents) DESC LIMIT 10",
    )?;
    let rows = stmt.query_map(params![from, to], |row| {
        Ok(json!({
            "product_id": row.get::<_, Option<String>>(0)?,
            "name": row.get::<_, String>(1)?,
            "qty_milli": row.get::<_, i64>(2)?,
            "total_cents": row.get::<_, i64>(3)?,
        }))
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<Value>>>()?)
}

/// Lo cobrado por forma de pago, leído de los pagos de cada venta: una venta mixta suma a
/// cada forma lo suyo y el efectivo cuenta sin el cambio. Las ventas viejas sin desglose de
/// pagos cuentan completas en su forma de pago, y las devoluciones se restan de su método.
fn query_by_method(conn: &Connection, from: i64, to: i64) -> Result<Vec<Value>> {
    const LIVE: &str = "s.status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)
           AND s.created_at BETWEEN ?1 AND ?2";
    let mut stmt = conn.prepare(&format!(
        "SELECT method, SUM(cnt), COALESCE(SUM(amount), 0) FROM (
             SELECT p.method AS method,
                    1 AS cnt,
                    SUM(p.amount_cents)
                      - CASE WHEN p.method = 'efectivo' THEN s.change_cents ELSE 0 END AS amount
             FROM sale_payments p JOIN sales s ON s.id = p.sale_id
             WHERE {LIVE}
             GROUP BY p.sale_id, p.method
             UNION ALL
             SELECT s.payment_method, 1 AS cnt, s.total_cents FROM sales s
             WHERE {LIVE}
               AND NOT EXISTS (SELECT 1 FROM sale_payments p WHERE p.sale_id = s.id)
             UNION ALL
             SELECT sr.method, 0 AS cnt, -sr.amount_cents
             FROM sale_refunds sr
             WHERE sr.created_at BETWEEN ?1 AND ?2
         ) GROUP BY method ORDER BY 3 DESC"
    ))?;
    let rows = stmt.query_map(params![from, to], |row| {
        let m: String = row.get(0)?;
        Ok(json!({
            "method": m,
            "label": payment_method_label(&m),
            "count": row.get::<_, i64>(1)?,
            "total_cents": row.get::<_, i64>(2)?,
        }))
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<Value>>>()?)
}

fn query_by_day(conn: &Connection, from: i64, to: i64) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT strftime('%Y-%m-%d', s.created_at / 1000, 'unixepoch', 'localtime') AS day,
                COUNT(*), COALESCE(SUM(s.total_cents), 0)
         FROM sales s
         WHERE s.status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)
           AND s.created_at BETWEEN ?1 AND ?2
         GROUP BY day ORDER BY day",
    )?;
    let rows = stmt.query_map(params![from, to], |row| {
        Ok(json!({
            "day": row.get::<_, String>(0)?,
            "count": row.get::<_, i64>(1)?,
            "total_cents": row.get::<_, i64>(2)?,
        }))
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<Value>>>()?)
}

/// Meses con ventas vigentes, del más reciente al más viejo, con cuántos tickets tuvo cada uno.
/// Con esto la pantalla ofrece ver un mes o un año concreto (útil cuando la historia viene de
/// otro sistema y el mes actual casi no tiene datos).
pub fn sales_months(conn: &Connection) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT strftime('%Y-%m', s.created_at / 1000, 'unixepoch', 'localtime') AS month, COUNT(*)
         FROM sales s
         WHERE s.status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)
         GROUP BY month ORDER BY month DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(json!({
            "month": row.get::<_, String>(0)?,
            "tickets": row.get::<_, i64>(1)?,
        }))
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<Value>>>()?)
}

pub fn bootstrap(conn: &Connection, device_id: &str) -> Result<Value> {
    let recent = list_sales(conn, 0, i64::MAX / 2, 20)?;
    // El ticket en pantalla usa el mismo encabezado y pie que el impreso.
    let settings = super::settings::get_all_settings(conn)?;
    Ok(json!({
        "business_name": settings["businessName"],
        "receipt_footer": settings["receiptFooter"],
        "products": list_products(conn, "", false, 500)?,
        "customers": list_customers(conn, "")?,
        "cash": cash_status(conn, device_id)?,
        "recent_sales": recent,
    }))
}
