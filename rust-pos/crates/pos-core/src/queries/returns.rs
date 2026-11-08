//! Consultas de devoluciones y venta para devolución (R31–R34a).

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::error::{CoreError, Result};

pub fn sale_for_return(conn: &Connection, sale_id: &str) -> Result<Value> {
    let sale = conn
        .query_row(
            "SELECT s.id, s.folio, s.created_at, s.total_cents, s.payment_method, s.customer_id,
                    COALESCE(c.name, ''), s.status
             FROM sales s LEFT JOIN customers c ON c.id = s.customer_id
             WHERE s.id = ?1",
            params![sale_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, String>(7)?,
                ))
            },
        )
        .optional()?;

    let (id, folio, created_at, total_cents, method, cust_id, cust_name, status) = match sale {
        Some(s) => s,
        None => return Err(CoreError::msg("La venta no existe.")),
    };

    // R34a: Bloquear devolución si la venta está marcada cancelada o si existe registro en sale_cancellations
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

    let refunded_total_cents: i64 = conn.query_row(
        "SELECT COALESCE(SUM(amount_cents), 0) FROM sale_refunds WHERE sale_id = ?1",
        params![sale_id],
        |r| r.get(0),
    )?;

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

            let available_qty = (qty_milli - refunded_qty).max(0);
            let available_cents = (paid_cents - refunded_amt).max(0);

            Ok(json!({
                "saleItemId": item_id,
                "productId": prod_id,
                "name": name,
                "qtyMilli": qty_milli,
                "refundedQtyMilli": refunded_qty,
                "availableQtyMilli": available_qty,
                "unitPriceCents": unit_price,
                "unitCostCents": unit_cost,
                "paidCents": paid_cents,
                "refundedAmountCents": refunded_amt,
                "availableAmountCents": available_cents,
            }))
        })?
        .collect::<rusqlite::Result<Vec<Value>>>()?;

    Ok(json!({
        "saleId": id,
        "folio": folio,
        "createdAt": created_at,
        "totalCents": total_cents,
        "paymentMethod": method,
        "customerId": cust_id,
        "customerName": cust_name,
        "refundedTotalCents": refunded_total_cents,
        "lines": lines,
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
