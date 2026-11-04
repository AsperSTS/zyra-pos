//! Reportes básicos y datos de arranque para la interfaz.

use rusqlite::{params, Connection};
use serde_json::{json, Value};

use super::cash::cash_status;
use super::catalog::list_products;
use super::customers::list_customers;
use super::sales::list_sales;
use crate::error::Result;

pub fn report(conn: &Connection, from: i64, to: i64) -> Result<Value> {
    let (count, total, discount, paid): (i64, i64, i64, i64) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(total_cents), 0), COALESCE(SUM(discount_cents), 0),
                COALESCE(SUM(paid_cents), 0)
         FROM sales s
         WHERE s.status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)
           AND s.created_at BETWEEN ?1 AND ?2",
        params![from, to],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?;

    let profit: i64 = conn.query_row(
        "SELECT COALESCE(SUM(i.subtotal_cents - (i.unit_cost_cents * i.qty_milli + 500) / 1000), 0)
         FROM sale_items i JOIN sales s ON s.id = i.sale_id
         WHERE s.status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)
           AND s.created_at BETWEEN ?1 AND ?2
           AND i.unit_cost_cents IS NOT NULL",
        params![from, to],
        |row| row.get(0),
    )?;

    let expenses: i64 = conn.query_row(
        "SELECT COALESCE(SUM(amount_cents), 0) FROM expenses
         WHERE created_at BETWEEN ?1 AND ?2",
        params![from, to],
        |row| row.get(0),
    )?;

    let mut top_stmt = conn.prepare(
        "SELECT i.product_id, i.name, SUM(i.qty_milli), SUM(i.subtotal_cents)
         FROM sale_items i JOIN sales s ON s.id = i.sale_id
         WHERE s.status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)
           AND s.created_at BETWEEN ?1 AND ?2
         GROUP BY i.product_id, i.name
         ORDER BY SUM(i.subtotal_cents) DESC LIMIT 10",
    )?;
    let top_rows = top_stmt.query_map(params![from, to], |row| {
        Ok(json!({
            "product_id": row.get::<_, Option<String>>(0)?,
            "name": row.get::<_, String>(1)?,
            "qty_milli": row.get::<_, i64>(2)?,
            "total_cents": row.get::<_, i64>(3)?,
        }))
    })?;
    let mut top = Vec::new();
    for row in top_rows {
        top.push(row?);
    }

    let mut method_stmt = conn.prepare(
        "SELECT payment_method, COUNT(*), COALESCE(SUM(total_cents), 0)
         FROM sales s
         WHERE s.status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)
           AND s.created_at BETWEEN ?1 AND ?2
         GROUP BY payment_method ORDER BY 3 DESC",
    )?;
    let method_rows = method_stmt.query_map(params![from, to], |row| {
        Ok(json!({
            "method": row.get::<_, String>(0)?,
            "count": row.get::<_, i64>(1)?,
            "total_cents": row.get::<_, i64>(2)?,
        }))
    })?;
    let mut methods = Vec::new();
    for row in method_rows {
        methods.push(row?);
    }

    let mut day_stmt = conn.prepare(
        "SELECT strftime('%Y-%m-%d', s.created_at / 1000, 'unixepoch', 'localtime') AS day,
                COUNT(*), COALESCE(SUM(s.total_cents), 0)
         FROM sales s
         WHERE s.status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)
           AND s.created_at BETWEEN ?1 AND ?2
         GROUP BY day ORDER BY day",
    )?;
    let day_rows = day_stmt.query_map(params![from, to], |row| {
        Ok(json!({
            "day": row.get::<_, String>(0)?,
            "count": row.get::<_, i64>(1)?,
            "total_cents": row.get::<_, i64>(2)?,
        }))
    })?;
    let mut days = Vec::new();
    for row in day_rows {
        days.push(row?);
    }

    Ok(json!({
        "tickets": count,
        "total_cents": total,
        "discount_cents": discount,
        "paid_cents": paid,
        "profit_cents": profit,
        "expenses_cents": expenses,
        "net_cents": profit - expenses,
        "average_ticket_cents": if count > 0 { total / count } else { 0 },
        "top_products": top,
        "by_method": methods,
        "by_day": days,
    }))
}

pub fn bootstrap(conn: &Connection, device_id: &str) -> Result<Value> {
    let recent = list_sales(conn, 0, i64::MAX / 2, 20)?;
    Ok(json!({
        "products": list_products(conn, "", false, 500)?,
        "customers": list_customers(conn, "")?,
        "cash": cash_status(conn, device_id)?,
        "recent_sales": recent,
    }))
}
