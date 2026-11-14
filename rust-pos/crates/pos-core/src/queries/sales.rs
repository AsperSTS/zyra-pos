//! Consultas de lectura para ventas.

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::error::Result;

/// Forma de pago que resume una venta `s`, leída de sus pagos: la única usada o `mixto` si
/// hubo más de una. La columna `payment_method` guarda solo la primera forma capturada; con
/// esto una venta pagada en parte con tarjeta no sale como "Efectivo" en listas y tickets.
/// Las ventas viejas sin desglose de pagos conservan su columna.
pub(crate) const PAYMENT_METHOD_SQL: &str = "COALESCE(
    (SELECT CASE WHEN COUNT(DISTINCT sp.method) > 1 THEN 'mixto' ELSE MIN(sp.method) END
     FROM sale_payments sp WHERE sp.sale_id = s.id),
    s.payment_method)";

pub fn list_sales_cursor(
    conn: &Connection,
    from: i64,
    to: i64,
    limit: i64,
    cursor_created_at: Option<i64>,
    cursor_id: Option<&str>,
) -> Result<Vec<Value>> {
    let has_cursor = cursor_created_at.is_some() && cursor_id.is_some();
    let c_time = cursor_created_at.unwrap_or_default();
    let c_id = cursor_id.unwrap_or_default();

    let sql = format!(
        "SELECT s.id, s.folio, s.device_id, s.created_at, s.subtotal_cents,
                s.discount_cents, s.total_cents, s.paid_cents, s.change_cents,
                {PAYMENT_METHOD_SQL}, s.customer_id,
                CASE WHEN sc.sale_id IS NOT NULL THEN 'cancelada' ELSE s.status END AS status,
                s.note,
                COALESCE(sc.reason, s.cancel_reason, '') AS cancel_reason,
                (SELECT COUNT(*) FROM sale_items i WHERE i.sale_id = s.id) AS items,
                (SELECT group_concat(i.name, ', ') FROM sale_items i WHERE i.sale_id = s.id) AS summary
         FROM sales s
         LEFT JOIN sale_cancellations sc ON sc.sale_id = s.id
         WHERE s.created_at >= ?1 AND s.created_at <= ?2
           AND (?4 = 0 OR (s.created_at < ?5 OR (s.created_at = ?5 AND s.id < ?6)))
         ORDER BY s.created_at DESC, s.id DESC
         LIMIT ?3"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(
        params![from, to, limit, has_cursor as i64, c_time, c_id],
        |row| {
            Ok(json!({
                "id": row.get::<_, String>(0)?,
                "folio": row.get::<_, String>(1)?,
                "device_id": row.get::<_, String>(2)?,
                "created_at": row.get::<_, i64>(3)?,
                "subtotal_cents": row.get::<_, i64>(4)?,
                "discount_cents": row.get::<_, i64>(5)?,
                "total_cents": row.get::<_, i64>(6)?,
                "paid_cents": row.get::<_, i64>(7)?,
                "change_cents": row.get::<_, i64>(8)?,
                "payment_method": row.get::<_, String>(9)?,
                "customer_id": row.get::<_, Option<String>>(10)?,
                "status": row.get::<_, String>(11)?,
                "note": row.get::<_, String>(12)?,
                "cancel_reason": row.get::<_, String>(13)?,
                "items": row.get::<_, i64>(14)?,
                "summary": row.get::<_, Option<String>>(15)?,
            }))
        },
    )?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn list_sales(conn: &Connection, from: i64, to: i64, limit: i64) -> Result<Vec<Value>> {
    list_sales_cursor(conn, from, to, limit, None, None)
}

/// Datos del ticket; una venta con registro de cancelación sale como cancelada.
fn sale_header(conn: &Connection, id: &str) -> Result<Option<Value>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT s.id, s.folio, s.device_id, s.created_at, s.subtotal_cents,
                    s.discount_cents, s.total_cents, s.paid_cents, s.change_cents,
                    {PAYMENT_METHOD_SQL}, s.customer_id,
                    CASE WHEN sc.sale_id IS NOT NULL THEN 'cancelada' ELSE s.status END AS status,
                    s.note,
                    COALESCE(sc.reason, s.cancel_reason, '') AS cancel_reason
             FROM sales s
             LEFT JOIN sale_cancellations sc ON sc.sale_id = s.id
             WHERE s.id = ?1"
            ),
            params![id],
            |row| {
                Ok(json!({
                    "id": row.get::<_, String>(0)?,
                    "folio": row.get::<_, String>(1)?,
                    "device_id": row.get::<_, String>(2)?,
                    "created_at": row.get::<_, i64>(3)?,
                    "subtotal_cents": row.get::<_, i64>(4)?,
                    "discount_cents": row.get::<_, i64>(5)?,
                    "total_cents": row.get::<_, i64>(6)?,
                    "paid_cents": row.get::<_, i64>(7)?,
                    "change_cents": row.get::<_, i64>(8)?,
                    "payment_method": row.get::<_, String>(9)?,
                    "customer_id": row.get::<_, Option<String>>(10)?,
                    "status": row.get::<_, String>(11)?,
                    "note": row.get::<_, String>(12)?,
                    "cancel_reason": row.get::<_, String>(13)?,
                }))
            },
        )
        .optional()?)
}

/// Renglones del ticket en el orden en que se capturaron, con el nombre de su promoción.
fn sale_items_of(conn: &Connection, id: &str) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT si.id, si.product_id, si.code, si.name, si.qty_milli, si.unit_price_cents,
                si.unit_cost_cents, si.discount_cents, si.subtotal_cents, si.promo_id,
                p.name AS promo_name
         FROM sale_items si
         LEFT JOIN promotions p ON p.id = si.promo_id
         WHERE si.sale_id = ?1 ORDER BY si.rowid",
    )?;
    let rows = stmt.query_map(params![id], |row| {
        let promo_id: Option<String> = row.get(9)?;
        let mut promo_name: Option<String> = row.get(10)?;
        if promo_name.is_none()
            && promo_id
                .as_deref()
                .is_some_and(|pid| pid.starts_with("cust_special:"))
        {
            promo_name = Some("Precio especial cliente".to_string());
        }
        Ok(json!({
            "id": row.get::<_, String>(0)?,
            "product_id": row.get::<_, Option<String>>(1)?,
            "code": row.get::<_, String>(2)?,
            "name": row.get::<_, String>(3)?,
            "qty_milli": row.get::<_, i64>(4)?,
            "unit_price_cents": row.get::<_, i64>(5)?,
            "unit_cost_cents": row.get::<_, Option<i64>>(6)?,
            "discount_cents": row.get::<_, i64>(7)?,
            "subtotal_cents": row.get::<_, i64>(8)?,
            "promo_id": promo_id,
            "promo_name": promo_name,
        }))
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Formas de pago de la venta, en el orden en que se cobraron.
fn sale_payments_of(conn: &Connection, id: &str) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT method, amount_cents, reference FROM sale_payments WHERE sale_id = ?1 ORDER BY rowid",
    )?;
    let rows = stmt.query_map(params![id], |r| {
        Ok(json!({
            "method": r.get::<_, String>(0)?,
            "amount_cents": r.get::<_, i64>(1)?,
            "reference": r.get::<_, Option<String>>(2)?,
        }))
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Una venta con sus renglones y pagos, o `None` si no existe.
pub fn get_sale(conn: &Connection, id: &str) -> Result<Option<Value>> {
    let Some(mut sale) = sale_header(conn, id)? else {
        return Ok(None);
    };
    if let Some(object) = sale.as_object_mut() {
        object.insert("items".to_string(), Value::Array(sale_items_of(conn, id)?));
        object.insert(
            "payments".to_string(),
            Value::Array(sale_payments_of(conn, id)?),
        );
    }
    Ok(Some(sale))
}
