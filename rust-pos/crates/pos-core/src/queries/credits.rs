//! Consultas de créditos, fiados y préstamos a plazos (R41–R46).

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::error::Result;

/// Nota del crédito lista para mostrar. El fiado de una venta guarda "Venta folio " sin número
/// (el folio se asigna al guardar la venta, después de armar la nota); aquí se completa con el
/// folio real de la venta ligada, también en los créditos ya registrados.
fn shown_note(notes: &str, folio: &str) -> String {
    if notes.trim() != "Venta folio" {
        return notes.to_string();
    }
    if folio.is_empty() {
        "Venta a fiado".to_string()
    } else {
        format!("Venta folio {folio}")
    }
}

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
        "notes": shown_note(&notes, &folio),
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

/// Datos del crédito y lo ya abonado y ajustado (centavos).
struct CreditHead {
    credit_id: String,
    customer_id: String,
    customer_name: String,
    phone: String,
    sale_id: Option<String>,
    folio: String,
    term_type: String,
    principal: i64,
    down_payment: i64,
    installments_count: u32,
    frequency: String,
    item_description: String,
    notes: String,
    created_at: i64,
    paid: i64,
    adjustments: i64,
}

fn load_credit_head(conn: &Connection, credit_id: &str) -> Result<Option<CreditHead>> {
    Ok(conn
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
                Ok(CreditHead {
                    credit_id: row.get(0)?,
                    customer_id: row.get(1)?,
                    customer_name: row.get(2)?,
                    phone: row.get(3)?,
                    sale_id: row.get(4)?,
                    folio: row.get(5)?,
                    term_type: row.get(6)?,
                    principal: row.get(7)?,
                    down_payment: row.get(8)?,
                    installments_count: row.get(9)?,
                    frequency: row.get(10)?,
                    item_description: row.get(11)?,
                    notes: row.get(12)?,
                    created_at: row.get(13)?,
                    paid: row.get(14)?,
                    adjustments: row.get(15)?,
                })
            },
        )
        .optional()?)
}

/// Estado del crédito según lo que falta por pagar (negativo = el cliente pagó de más).
fn credit_status(pending: i64) -> &'static str {
    match pending {
        p if p < 0 => "saldo_a_favor",
        0 => "liquidado",
        _ => "al_corriente",
    }
}

/// El JSON que lee la pantalla; cada dato va en camelCase y en snake_case por compatibilidad.
fn credit_json(h: &CreditHead, installments: Vec<Value>, payments: Vec<Value>) -> Value {
    let pending = h.principal - h.paid + h.adjustments;
    let saldo_a_favor = if pending < 0 { -pending } else { 0 };
    json!({
        "creditId": h.credit_id,
        "credit_id": h.credit_id,
        "customerId": h.customer_id,
        "customer_id": h.customer_id,
        "customerName": h.customer_name,
        "customer_name": h.customer_name,
        "phone": h.phone,
        "saleId": h.sale_id,
        "sale_id": h.sale_id,
        "folio": h.folio,
        "termType": h.term_type,
        "term_type": h.term_type,
        "principalCents": h.principal,
        "principal_cents": h.principal,
        "downPaymentCents": h.down_payment,
        "down_payment_cents": h.down_payment,
        "installmentsCount": h.installments_count,
        "installments_count": h.installments_count,
        "frequency": h.frequency,
        "itemDescription": h.item_description,
        "item_description": h.item_description,
        "notes": shown_note(&h.notes, &h.folio),
        "createdAt": h.created_at,
        "created_at": h.created_at,
        "paidCents": h.paid,
        "paid_cents": h.paid,
        "adjustmentsCents": h.adjustments,
        "adjustments_cents": h.adjustments,
        "pendingCents": pending.max(0),
        "pending_cents": pending.max(0),
        "balanceCents": pending,
        "balance_cents": pending,
        "saldoAFavorCents": saldo_a_favor,
        "saldo_a_favor_cents": saldo_a_favor,
        "isPaid": pending <= 0,
        "is_paid": pending <= 0,
        "status": credit_status(pending),
        "installments": installments,
        "payments": payments,
    })
}

pub fn credit_detail(conn: &Connection, credit_id: &str, now_ms: i64) -> Result<Option<Value>> {
    let Some(head) = load_credit_head(conn, credit_id)? else {
        return Ok(None);
    };
    let installments = load_installments(conn, credit_id, head.paid, now_ms)?;
    let payments = load_payments(conn, credit_id)?;
    Ok(Some(credit_json(&head, installments, payments)))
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
