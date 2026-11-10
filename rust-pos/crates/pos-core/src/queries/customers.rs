//! Consultas de lectura para clientes.

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::error::Result;
use crate::normalize;

pub fn list_customers(conn: &Connection, query: &str) -> Result<Vec<Value>> {
    let needle = normalize(query);
    let like = format!("%{needle}%");
    let mut stmt = conn.prepare(
        "SELECT c.id, c.name, c.phone, c.note,
            COALESCE((SELECT SUM(crd.principal_cents) FROM credits crd WHERE crd.customer_id = c.id),
                     (SELECT SUM(total_cents) FROM sales s
                      WHERE s.customer_id = c.id AND s.payment_method = 'fiado'
                        AND s.status = 'cerrada'
                        AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)),
                     0)
            + COALESCE((SELECT SUM(amount_cents) FROM loans WHERE customer_id = c.id), 0)
            - COALESCE((SELECT SUM(p.amount_cents) FROM credit_payments p WHERE p.customer_id = c.id), 0)
            - COALESCE((SELECT SUM(amount_cents) FROM payments p WHERE p.customer_id = c.id), 0)
            - COALESCE((SELECT SUM(lp.amount_cents) FROM loan_payments lp JOIN loans l ON l.id = lp.loan_id WHERE l.customer_id = c.id), 0)
            + COALESCE((SELECT SUM(a.delta_cents) FROM credit_adjustments a WHERE a.customer_id = c.id), 0)
            AS balance_cents,
            (SELECT MAX(created_at) FROM sales s
             WHERE s.customer_id = c.id AND s.status = 'cerrada'
               AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)) AS last_sale,
            c.tax_id, c.tax_name, c.tax_zip, c.tax_regime
         FROM customers c
         WHERE (?1 = '' OR c.name LIKE ?2 OR c.phone LIKE ?2)
         ORDER BY balance_cents DESC, c.name COLLATE ES",
    )?;
    let rows = stmt.query_map(params![needle, like], |row| {
        Ok(json!({
            "id": row.get::<_, String>(0)?,
            "name": row.get::<_, String>(1)?,
            "phone": row.get::<_, String>(2)?,
            "note": row.get::<_, String>(3)?,
            "balance_cents": row.get::<_, i64>(4)?,
            "last_sale": row.get::<_, Option<i64>>(5)?,
            "tax_id": row.get::<_, Option<String>>(6)?,
            "tax_name": row.get::<_, Option<String>>(7)?,
            "tax_zip": row.get::<_, Option<String>>(8)?,
            "tax_regime": row.get::<_, Option<String>>(9)?,
        }))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Movimientos del estado de cuenta junto con lo que suman (todo en centavos).
#[derive(Default)]
struct StatementBuilder {
    movements: Vec<Value>,
    total_credit: i64,
    total_paid: i64,
    total_adjustments: i64,
}

/// Créditos vigentes y cerrados: suman a lo que el cliente debe.
fn add_credits(conn: &Connection, customer_id: &str, out: &mut StatementBuilder) -> Result<()> {
    let mut stmt = conn.prepare(
        "SELECT credit_id, principal_cents, term_type, item_description, created_at, sale_id
         FROM credits WHERE customer_id = ?1 ORDER BY created_at ASC",
    )?;
    let rows = stmt.query_map(params![customer_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, i64>(4)?,
            r.get::<_, Option<String>>(5)?,
        ))
    })?;
    for row in rows {
        let (id, principal, term, desc, created_at, sale_id) = row?;
        out.total_credit += principal;
        out.movements.push(json!({
            "type": "credit",
            "id": id,
            "saleId": sale_id,
            "termType": term,
            "description": desc,
            "amountCents": principal,
            "createdAt": created_at,
        }));
    }
    Ok(())
}

/// Abonos a créditos: restan (se muestran en negativo).
fn add_credit_payments(
    conn: &Connection,
    customer_id: &str,
    out: &mut StatementBuilder,
) -> Result<()> {
    let mut stmt = conn.prepare(
        "SELECT payment_id, credit_id, amount_cents, method, note, created_at
         FROM credit_payments WHERE customer_id = ?1 ORDER BY created_at ASC",
    )?;
    let rows = stmt.query_map(params![customer_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, i64>(5)?,
        ))
    })?;
    for row in rows {
        let (id, credit_id, amount, method, note, created_at) = row?;
        out.total_paid += amount;
        out.movements.push(json!({
            "type": "payment",
            "id": id,
            "creditId": credit_id,
            "method": method,
            "note": note,
            "amountCents": -amount,
            "createdAt": created_at,
        }));
    }
    Ok(())
}

/// Ajustes de crédito: pueden sumar o restar.
fn add_adjustments(conn: &Connection, customer_id: &str, out: &mut StatementBuilder) -> Result<()> {
    let mut stmt = conn.prepare(
        "SELECT adjustment_id, credit_id, delta_cents, reason, created_at
         FROM credit_adjustments WHERE customer_id = ?1 ORDER BY created_at ASC",
    )?;
    let rows = stmt.query_map(params![customer_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, i64>(4)?,
        ))
    })?;
    for row in rows {
        let (id, credit_id, delta, reason, created_at) = row?;
        out.total_adjustments += delta;
        out.movements.push(json!({
            "type": "adjustment",
            "id": id,
            "creditId": credit_id,
            "reason": reason,
            "amountCents": delta,
            "createdAt": created_at,
        }));
    }
    Ok(())
}

/// Préstamos de la época anterior a los créditos: suman a lo que debe.
fn add_legacy_loans(
    conn: &Connection,
    customer_id: &str,
    out: &mut StatementBuilder,
) -> Result<()> {
    let mut stmt = conn.prepare(
        "SELECT id, amount_cents, note, created_at FROM loans WHERE customer_id = ?1 ORDER BY created_at ASC",
    )?;
    let rows = stmt.query_map(params![customer_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, i64>(3)?,
        ))
    })?;
    for row in rows {
        let (id, amount, note, created_at) = row?;
        out.total_credit += amount;
        out.movements.push(json!({
            "type": "loan",
            "id": id,
            "description": note,
            "amountCents": amount,
            "createdAt": created_at,
        }));
    }
    Ok(())
}

/// Abonos a esos préstamos viejos.
fn add_legacy_loan_payments(
    conn: &Connection,
    customer_id: &str,
    out: &mut StatementBuilder,
) -> Result<()> {
    let mut stmt = conn.prepare(
        "SELECT lp.id, lp.loan_id, lp.amount_cents, lp.method, lp.note, lp.created_at
         FROM loan_payments lp JOIN loans l ON l.id = lp.loan_id
         WHERE l.customer_id = ?1 ORDER BY lp.created_at ASC",
    )?;
    let rows = stmt.query_map(params![customer_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, i64>(5)?,
        ))
    })?;
    for row in rows {
        let (id, loan_id, amount, method, note, created_at) = row?;
        out.total_paid += amount;
        out.movements.push(json!({
            "type": "loan_payment",
            "id": id,
            "loanId": loan_id,
            "method": method,
            "note": note,
            "amountCents": -amount,
            "createdAt": created_at,
        }));
    }
    Ok(())
}

/// Pagos sueltos a la deuda del cliente, de la época anterior a los créditos.
fn add_legacy_payments(
    conn: &Connection,
    customer_id: &str,
    out: &mut StatementBuilder,
) -> Result<()> {
    let mut stmt = conn.prepare(
        "SELECT id, amount_cents, method, note, created_at FROM payments WHERE customer_id = ?1 ORDER BY created_at ASC",
    )?;
    let rows = stmt.query_map(params![customer_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, i64>(4)?,
        ))
    })?;
    for row in rows {
        let (id, amount, method, note, created_at) = row?;
        out.total_paid += amount;
        out.movements.push(json!({
            "type": "payment_legacy",
            "id": id,
            "method": method,
            "note": note,
            "amountCents": -amount,
            "createdAt": created_at,
        }));
    }
    Ok(())
}

/// Estado de cuenta cronológico: créditos, abonos, ajustes y los movimientos de la época anterior (TS.1, B25, R41-R46).
pub fn customer_statement(conn: &Connection, customer_id: &str) -> Result<Value> {
    let customer: Option<(String, Option<String>, Option<String>)> = conn
        .query_row(
            "SELECT name, phone, note FROM customers WHERE id = ?1",
            params![customer_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((name, phone, note)) = customer else {
        return Err(crate::error::CoreError::msg("Cliente no encontrado"));
    };

    let mut out = StatementBuilder::default();
    add_credits(conn, customer_id, &mut out)?;
    add_credit_payments(conn, customer_id, &mut out)?;
    add_adjustments(conn, customer_id, &mut out)?;
    add_legacy_loans(conn, customer_id, &mut out)?;
    add_legacy_loan_payments(conn, customer_id, &mut out)?;
    add_legacy_payments(conn, customer_id, &mut out)?;
    out.movements
        .sort_by_key(|m| m.get("createdAt").and_then(|v| v.as_i64()).unwrap_or(0));

    Ok(json!({
        "customerId": customer_id,
        "name": name,
        "phone": phone,
        "note": note,
        "totalCreditCents": out.total_credit,
        "totalPaidCents": out.total_paid,
        "totalAdjustmentsCents": out.total_adjustments,
        "balanceCents": out.total_credit - out.total_paid + out.total_adjustments,
        "movements": out.movements,
    }))
}

/// Antigüedad de saldos de créditos (aging) agrupado en cubos de vencimiento (TS.1, B25, R41-R46).
pub fn credit_aging(conn: &Connection, now_ms: i64) -> Result<Value> {
    let day_ms = 86_400_000i64;
    let mut current_cents = 0i64;
    let mut days_1_30_cents = 0i64;
    let mut days_31_60_cents = 0i64;
    let mut days_61_90_cents = 0i64;
    let mut days_90_plus_cents = 0i64;

    let mut stmt = conn.prepare(
        "SELECT c.credit_id, c.customer_id, cust.name, c.principal_cents,
                COALESCE((SELECT SUM(p.amount_cents) FROM credit_payments p WHERE p.credit_id = c.credit_id), 0) AS paid,
                COALESCE((SELECT SUM(a.delta_cents) FROM credit_adjustments a WHERE a.credit_id = c.credit_id), 0) AS adj,
                (SELECT MIN(ci.due_date) FROM credit_installments ci WHERE ci.credit_id = c.credit_id) AS first_due,
                c.created_at
         FROM credits c
         JOIN customers cust ON cust.id = c.customer_id",
    )?;

    let mut customers_breakdown: Vec<Value> = Vec::new();

    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, i64>(4)?,
            row.get::<_, i64>(5)?,
            row.get::<_, Option<i64>>(6)?,
            row.get::<_, i64>(7)?,
        ))
    })?;

    for row in rows {
        let (credit_id, customer_id, name, principal, paid, adj, first_due, created_at) = row?;
        let pending = principal - paid + adj;
        if pending <= 0 {
            continue;
        }

        let due_date = first_due.unwrap_or(created_at + 15 * day_ms);
        let overdue_days = if now_ms > due_date {
            (now_ms - due_date) / day_ms
        } else {
            0
        };

        if overdue_days == 0 {
            current_cents += pending;
        } else if overdue_days <= 30 {
            days_1_30_cents += pending;
        } else if overdue_days <= 60 {
            days_31_60_cents += pending;
        } else if overdue_days <= 90 {
            days_61_90_cents += pending;
        } else {
            days_90_plus_cents += pending;
        }

        customers_breakdown.push(json!({
            "creditId": credit_id,
            "customerId": customer_id,
            "customerName": name,
            "pendingCents": pending,
            "overdueDays": overdue_days,
            "dueDate": due_date,
        }));
    }

    let total_pending_cents =
        current_cents + days_1_30_cents + days_31_60_cents + days_61_90_cents + days_90_plus_cents;

    Ok(json!({
        "currentCents": current_cents,
        "days1To30Cents": days_1_30_cents,
        "days31To60Cents": days_31_60_cents,
        "days61To90Cents": days_61_90_cents,
        "days90PlusCents": days_90_plus_cents,
        "totalPendingCents": total_pending_cents,
        "customers": customers_breakdown,
    }))
}
