//! Consultas de créditos, fiados y préstamos a plazos (R41–R46).

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::error::Result;

fn map_credit_row(row: &rusqlite::Row<'_>, now_ms: i64) -> rusqlite::Result<Value> {
    let credit_id: String = row.get(0)?;
    let cust_id: String = row.get(1)?;
    let cust_name: String = row.get(2)?;
    let phone: String = row.get(3)?;
    let sale_id: Option<String> = row.get(4)?;
    let folio: String = row.get(5)?;
    let term_type: String = row.get(6)?;
    let principal: i64 = row.get(7)?;
    let down_payment: i64 = row.get(8)?;
    let inst_count: u32 = row.get(9)?;
    let freq: String = row.get(10)?;
    let item_desc: String = row.get(11)?;
    let notes: String = row.get(12)?;
    let created_at: i64 = row.get(13)?;
    let paid: i64 = row.get(14)?;
    let adj: i64 = row.get(15)?;
    let first_due: Option<i64> = row.get(16)?;

    let pending = principal - paid + adj;
    let is_paid = pending <= 0;
    let saldo_a_favor = if pending < 0 { -pending } else { 0 };

    let status = if pending < 0 {
        "saldo_a_favor"
    } else if pending == 0 {
        "liquidado"
    } else if let Some(due) = first_due {
        if due < now_ms {
            "vencido"
        } else {
            "al_corriente"
        }
    } else {
        "al_corriente"
    };

    Ok(json!({
        "creditId": credit_id,
        "customerId": cust_id,
        "customerName": cust_name,
        "phone": phone,
        "saleId": sale_id,
        "folio": folio,
        "termType": term_type,
        "principalCents": principal,
        "downPaymentCents": down_payment,
        "installmentsCount": inst_count,
        "frequency": freq,
        "itemDescription": item_desc,
        "notes": notes,
        "createdAt": created_at,
        "paidCents": paid,
        "adjustmentsCents": adj,
        "pendingCents": pending.max(0),
        "saldoAFavorCents": saldo_a_favor,
        "isPaid": is_paid,
        "status": status,
    }))
}

pub fn list_credits(
    conn: &Connection,
    customer_id: Option<&str>,
    now_ms: i64,
) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT c.credit_id, c.customer_id, cust.name, COALESCE(cust.phone, ''),
                c.sale_id, COALESCE(s.folio, ''), c.term_type, c.principal_cents,
                c.down_payment_cents, c.installments_count, c.frequency, c.item_description,
                c.notes, c.created_at,
                COALESCE((SELECT SUM(p.amount_cents) FROM credit_payments p WHERE p.credit_id = c.credit_id), 0) AS paid_cents,
                COALESCE((SELECT SUM(a.delta_cents) FROM credit_adjustments a WHERE a.credit_id = c.credit_id), 0) AS adj_cents,
                (SELECT MIN(ci.due_date) FROM credit_installments ci WHERE ci.credit_id = c.credit_id) AS first_due
         FROM credits c
         JOIN customers cust ON cust.id = c.customer_id
         LEFT JOIN sales s ON s.id = c.sale_id
         WHERE (?1 IS NULL OR c.customer_id = ?1)
         ORDER BY c.created_at DESC",
    )?;

    let rows = stmt.query_map(params![customer_id], |row| map_credit_row(row, now_ms))?;
    Ok(rows.collect::<rusqlite::Result<Vec<Value>>>()?)
}

fn load_installments(
    conn: &Connection,
    credit_id: &str,
    total_paid: i64,
    now_ms: i64,
) -> Result<Vec<Value>> {
    let mut inst_stmt = conn.prepare(
        "SELECT installment_num, due_date, amount_cents FROM credit_installments
         WHERE credit_id = ?1 ORDER BY installment_num ASC",
    )?;

    let mut remaining_pool = total_paid;
    let installments = inst_stmt
        .query_map(params![credit_id], |row| {
            let num: i64 = row.get(0)?;
            let due_date: Option<i64> = row.get(1)?;
            let amount: i64 = row.get(2)?;

            let paid_on_this = remaining_pool.min(amount);
            remaining_pool = (remaining_pool - paid_on_this).max(0);
            let pending_on_this = amount - paid_on_this;

            let is_inst_paid = paid_on_this >= amount;
            let status = if is_inst_paid {
                "pagado"
            } else if let Some(due) = due_date {
                if due < now_ms {
                    "vencido"
                } else {
                    "pendiente"
                }
            } else {
                "pendiente"
            };

            Ok(json!({
                "installmentNum": num,
                "installment_num": num,
                "dueDate": due_date,
                "due_date": due_date,
                "amountCents": amount,
                "amount_cents": amount,
                "paidCents": paid_on_this,
                "paid_cents": paid_on_this,
                "pendingCents": pending_on_this,
                "pending_cents": pending_on_this,
                "isPaid": is_inst_paid,
                "is_paid": is_inst_paid,
                "status": status,
            }))
        })?
        .collect::<rusqlite::Result<Vec<Value>>>()?;
    Ok(installments)
}

fn load_payments(conn: &Connection, credit_id: &str) -> Result<Vec<Value>> {
    let mut pay_stmt = conn.prepare(
        "SELECT payment_id, amount_cents, method, note, created_at, device_id FROM credit_payments
         WHERE credit_id = ?1 ORDER BY created_at DESC",
    )?;
    let payments = pay_stmt
        .query_map(params![credit_id], |row| {
            Ok(json!({
                "paymentId": row.get::<_, String>(0)?,
                "payment_id": row.get::<_, String>(0)?,
                "amountCents": row.get::<_, i64>(1)?,
                "amount_cents": row.get::<_, i64>(1)?,
                "method": row.get::<_, String>(2)?,
                "note": row.get::<_, String>(3)?,
                "createdAt": row.get::<_, i64>(4)?,
                "created_at": row.get::<_, i64>(4)?,
                "deviceId": row.get::<_, String>(5)?,
                "device_id": row.get::<_, String>(5)?,
            }))
        })?
        .collect::<rusqlite::Result<Vec<Value>>>()?;
    Ok(payments)
}

pub fn credit_detail(conn: &Connection, credit_id: &str, now_ms: i64) -> Result<Option<Value>> {
    let head = conn
        .query_row(
            "SELECT c.credit_id, c.customer_id, cust.name, COALESCE(cust.phone, ''),
                    c.sale_id, COALESCE(s.folio, ''), c.term_type, c.principal_cents,
                    c.down_payment_cents, c.installments_count, c.frequency, c.item_description,
                    c.notes, c.created_at,
                    COALESCE((SELECT SUM(p.amount_cents) FROM credit_payments p WHERE p.credit_id = c.credit_id), 0) AS paid_cents,
                    COALESCE((SELECT SUM(a.delta_cents) FROM credit_adjustments a WHERE a.credit_id = c.credit_id), 0) AS adj_cents
             FROM credits c
             JOIN customers cust ON cust.id = c.customer_id
             LEFT JOIN sales s ON s.id = c.sale_id
             WHERE c.credit_id = ?1",
            params![credit_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, i64>(7)?,
                    row.get::<_, i64>(8)?,
                    row.get::<_, u32>(9)?,
                    row.get::<_, String>(10)?,
                    row.get::<_, String>(11)?,
                    row.get::<_, String>(12)?,
                    row.get::<_, i64>(13)?,
                    row.get::<_, i64>(14)?,
                    row.get::<_, i64>(15)?,
                ))
            },
        )
        .optional()?;

    let (
        cid,
        cust_id,
        cust_name,
        phone,
        sale_id,
        folio,
        term_type,
        principal,
        down_payment,
        inst_count,
        freq,
        item_desc,
        notes,
        created_at,
        total_paid,
        adj,
    ) = match head {
        Some(h) => h,
        None => return Ok(None),
    };

    let pending = principal - total_paid + adj;
    let saldo_a_favor = if pending < 0 { -pending } else { 0 };
    let installments = load_installments(conn, credit_id, total_paid, now_ms)?;
    let payments = load_payments(conn, credit_id)?;

    let credit_status = if pending < 0 {
        "saldo_a_favor"
    } else if pending == 0 {
        "liquidado"
    } else {
        "al_corriente"
    };

    Ok(Some(json!({
        "creditId": cid,
        "credit_id": cid,
        "customerId": cust_id,
        "customer_id": cust_id,
        "customerName": cust_name,
        "customer_name": cust_name,
        "phone": phone,
        "saleId": sale_id,
        "sale_id": sale_id,
        "folio": folio,
        "termType": term_type,
        "term_type": term_type,
        "principalCents": principal,
        "principal_cents": principal,
        "downPaymentCents": down_payment,
        "down_payment_cents": down_payment,
        "installmentsCount": inst_count,
        "installments_count": inst_count,
        "frequency": freq,
        "itemDescription": item_desc,
        "item_description": item_desc,
        "notes": notes,
        "createdAt": created_at,
        "created_at": created_at,
        "paidCents": total_paid,
        "paid_cents": total_paid,
        "adjustmentsCents": adj,
        "adjustments_cents": adj,
        "pendingCents": pending.max(0),
        "pending_cents": pending.max(0),
        "balanceCents": pending,
        "balance_cents": pending,
        "saldoAFavorCents": saldo_a_favor,
        "saldo_a_favor_cents": saldo_a_favor,
        "isPaid": pending <= 0,
        "is_paid": pending <= 0,
        "status": credit_status,
        "installments": installments,
        "payments": payments,
    })))
}

pub fn credit_totals(conn: &Connection, _now_ms: i64) -> Result<Value> {
    let credits = list_credits(conn, None, _now_ms)?;
    let mut total_pending = 0i64;
    let mut total_saldo_a_favor = 0i64;
    let mut pending_count = 0i64;
    let mut overdue_count = 0i64;

    for c in &credits {
        let is_paid = c["isPaid"].as_bool().unwrap_or(false);
        if !is_paid {
            pending_count += 1;
            total_pending += c["pendingCents"].as_i64().unwrap_or(0);
            if c["status"] == "vencido" {
                overdue_count += 1;
            }
        }
        total_saldo_a_favor += c["saldoAFavorCents"].as_i64().unwrap_or(0);
    }

    Ok(json!({
        "totalPendingCents": total_pending,
        "total_pending_cents": total_pending,
        "totalSaldoAFavorCents": total_saldo_a_favor,
        "total_saldo_a_favor_cents": total_saldo_a_favor,
        "pendingCount": pending_count,
        "pending_count": pending_count,
        "overdueCount": overdue_count,
        "overdue_count": overdue_count,
    }))
}
