//! Consultas de devoluciones y venta para devolución (R31–R34a).

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use super::sales::PAYMENT_METHOD_SQL;
use crate::error::{CoreError, Result};

/// Datos de la venta que hacen falta para devolver: (id, folio, fecha, total, método, cliente, nombre, estado).
type SaleHeader = (
    String,
    String,
    i64,
    i64,
    String,
    Option<String>,
    String,
    String,
);

fn load_sale_header(conn: &Connection, sale_id: &str) -> Result<SaleHeader> {
    let sale = conn
        .query_row(
            &format!(
                "SELECT s.id, s.folio, s.created_at, s.total_cents, {PAYMENT_METHOD_SQL}, s.customer_id,
                    COALESCE(c.name, ''), s.status
             FROM sales s LEFT JOIN customers c ON c.id = s.customer_id
             WHERE s.id = ?1"
            ),
            params![sale_id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                ))
            },
        )
        .optional()?;
    sale.ok_or_else(|| CoreError::msg("La venta no existe."))
}

/// R34a: una venta cancelada (por estado o por registro de cancelación) no admite devoluciones.
fn ensure_not_cancelled(conn: &Connection, sale_id: &str, status: &str) -> Result<()> {
    let is_cancelled: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sale_cancellations WHERE sale_id = ?1)",
        params![sale_id],
        |r| r.get(0),
    )?;
    if status == "cancelada" || is_cancelled {
        return Err(CoreError::msg(
            "La venta está cancelada y no admite devoluciones.",
        ));
    }
    Ok(())
}

/// Renglones de la venta con lo ya devuelto y lo que todavía se puede devolver (R33).
fn refundable_lines(conn: &Connection, sale_id: &str) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT si.id, si.product_id, si.name, si.qty_milli, si.unit_price_cents, si.unit_cost_cents,
                si.subtotal_cents,
                COALESCE((SELECT SUM(srl.qty_milli) FROM sale_refund_lines srl WHERE srl.sale_item_id = si.id), 0),
                COALESCE((SELECT SUM(srl.amount_cents) FROM sale_refund_lines srl WHERE srl.sale_item_id = si.id), 0)
         FROM sale_items si
         WHERE si.sale_id = ?1",
    )?;
    let lines = stmt
        .query_map(params![sale_id], |row| {
            let item_id: String = row.get(0)?;
            let prod_id: Option<String> = row.get(1)?;
            let name: String = row.get(2)?;
            let qty_milli: i64 = row.get(3)?;
            let unit_price: i64 = row.get(4)?;
            let unit_cost: Option<i64> = row.get(5)?;
            let paid_cents: i64 = row.get(6)?;
            let refunded_qty: i64 = row.get(7)?;
            let refunded_amt: i64 = row.get(8)?;
            Ok(json!({
                "saleItemId": item_id,
                "productId": prod_id,
                "name": name,
                "qtyMilli": qty_milli,
                "refundedQtyMilli": refunded_qty,
                "availableQtyMilli": (qty_milli - refunded_qty).max(0),
                "unitPriceCents": unit_price,
                "unitCostCents": unit_cost,
                "paidCents": paid_cents,
                "refundedAmountCents": refunded_amt,
                "availableAmountCents": (paid_cents - refunded_amt).max(0),
            }))
        })?
        .collect::<rusqlite::Result<Vec<Value>>>()?;
    Ok(lines)
}

/// La venta lista para devolver: datos del ticket y, por renglón, lo que aún se puede devolver.
pub fn sale_for_return(conn: &Connection, sale_id: &str) -> Result<Value> {
    let (id, folio, created_at, total_cents, method, cust_id, cust_name, status) =
        load_sale_header(conn, sale_id)?;
    ensure_not_cancelled(conn, sale_id, &status)?;

    let refunded_total_cents: i64 = conn.query_row(
        "SELECT COALESCE(SUM(amount_cents), 0) FROM sale_refunds WHERE sale_id = ?1",
        params![sale_id],
        |r| r.get(0),
    )?;

    Ok(json!({
        "saleId": id,
        "folio": folio,
        "createdAt": created_at,
        "totalCents": total_cents,
        "paymentMethod": method,
        "customerId": cust_id,
        "customerName": cust_name,
        "refundedTotalCents": refunded_total_cents,
        "lines": refundable_lines(conn, sale_id)?,
    }))
}

pub fn list_refunds(conn: &Connection, limit: i64) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT r.refund_id, r.sale_id, s.folio, r.amount_cents, r.method, r.note, r.created_at, r.device_id
         FROM sale_refunds r
         JOIN sales s ON s.id = r.sale_id
         ORDER BY r.created_at DESC LIMIT ?1",
    )?;

    let rows = stmt.query_map(params![limit], |row| {
        Ok(json!({
            "refundId": row.get::<_, String>(0)?,
            "saleId": row.get::<_, String>(1)?,
            "folio": row.get::<_, String>(2)?,
            "amountCents": row.get::<_, i64>(3)?,
            "method": row.get::<_, String>(4)?,
            "note": row.get::<_, String>(5)?,
            "createdAt": row.get::<_, i64>(6)?,
            "deviceId": row.get::<_, String>(7)?,
        }))
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<Value>>>()?)
}
