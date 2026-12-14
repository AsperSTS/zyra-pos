//! Consultas de lectura para clientes.

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::error::Result;
use crate::normalize;

const LIST_CUSTOMERS_SQL: &str = "WITH
    credits_agg AS (SELECT customer_id, SUM(principal_cents) AS total FROM credits GROUP BY customer_id),
    sales_agg AS (
        SELECT s.customer_id, SUM(CASE WHEN s.payment_method = 'fiado' THEN s.total_cents END) AS fiado_total, MAX(s.created_at) AS last_sale
        FROM sales s WHERE s.customer_id IS NOT NULL AND s.status = 'cerrada'
          AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)
        GROUP BY s.customer_id
    ),
    loans_agg AS (SELECT customer_id, SUM(amount_cents) AS total FROM loans GROUP BY customer_id),
    credit_payments_agg AS (SELECT customer_id, SUM(amount_cents) AS total FROM credit_payments GROUP BY customer_id),
    payments_agg AS (SELECT customer_id, SUM(amount_cents) AS total FROM payments GROUP BY customer_id),
    loan_payments_agg AS (SELECT l.customer_id, SUM(lp.amount_cents) AS total FROM loan_payments lp JOIN loans l ON l.id = lp.loan_id GROUP BY l.customer_id),
    adjustments_agg AS (SELECT customer_id, SUM(delta_cents) AS total FROM credit_adjustments GROUP BY customer_id)
SELECT c.id, c.name, c.phone, c.note,
       COALESCE(ca.total, sa.fiado_total, 0) + COALESCE(la.total, 0) - COALESCE(cpa.total, 0) - COALESCE(pa.total, 0) - COALESCE(lpa.total, 0) + COALESCE(aa.total, 0) AS balance_cents,
       sa.last_sale, c.tax_id, c.tax_name, c.tax_zip, c.tax_regime
FROM customers c
LEFT JOIN credits_agg ca ON ca.customer_id = c.id LEFT JOIN sales_agg sa ON sa.customer_id = c.id
LEFT JOIN loans_agg la ON la.customer_id = c.id LEFT JOIN credit_payments_agg cpa ON cpa.customer_id = c.id
LEFT JOIN payments_agg pa ON pa.customer_id = c.id LEFT JOIN loan_payments_agg lpa ON lpa.customer_id = c.id
LEFT JOIN adjustments_agg aa ON aa.customer_id = c.id
WHERE (?1 = '' OR c.name LIKE ?2 OR c.phone LIKE ?2) ORDER BY balance_cents DESC, c.name COLLATE ES";

pub fn list_customers(conn: &Connection, query: &str) -> Result<Vec<Value>> {
    let needle = normalize(query);
    let like = format!("%{needle}%");
    let mut stmt = conn.prepare(LIST_CUSTOMERS_SQL)?;
    let rows = stmt.query_map(params![needle, like], |row| {
        Ok(json!({
            "id": row.get::<_, String>(0)?, "name": row.get::<_, String>(1)?,
            "phone": row.get::<_, String>(2)?, "note": row.get::<_, String>(3)?,
            "balance_cents": row.get::<_, i64>(4)?, "last_sale": row.get::<_, Option<i64>>(5)?,
            "tax_id": row.get::<_, Option<String>>(6)?, "tax_name": row.get::<_, Option<String>>(7)?,
            "tax_zip": row.get::<_, Option<String>>(8)?, "tax_regime": row.get::<_, Option<String>>(9)?,
        }))
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<Value>>>()?)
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

const DAY_MS: i64 = 86_400_000;

/// Cubo de antigüedad: 0 al corriente, 1 de 1 a 30 días, 2 de 31 a 60, 3 de 61 a 90, 4 más de 90.
fn aging_bucket(overdue_days: i64) -> usize {
    match overdue_days {
        d if d <= 0 => 0,
        1..=30 => 1,
        31..=60 => 2,
        61..=90 => 3,
        _ => 4,
    }
}

/// Un crédito con saldo pendiente, tal como sale de la base.
struct AgingRow {
    credit_id: String,
    customer_id: String,
    name: String,
    pending: i64,
    due_date: i64,
}

fn open_credits_with_balance(conn: &Connection) -> Result<Vec<AgingRow>> {
    let mut stmt = conn.prepare(
        "SELECT c.credit_id, c.customer_id, cust.name, c.principal_cents,
                COALESCE((SELECT SUM(p.amount_cents) FROM credit_payments p WHERE p.credit_id = c.credit_id), 0) AS paid,
                COALESCE((SELECT SUM(a.delta_cents) FROM credit_adjustments a WHERE a.credit_id = c.credit_id), 0) AS adj,
                (SELECT MIN(ci.due_date) FROM credit_installments ci WHERE ci.credit_id = c.credit_id) AS first_due,
                c.created_at
         FROM credits c
         JOIN customers cust ON cust.id = c.customer_id",
    )?;
    let rows = stmt.query_map([], |row| {
        let principal: i64 = row.get(3)?;
        let paid: i64 = row.get(4)?;
        let adj: i64 = row.get(5)?;
        let first_due: Option<i64> = row.get(6)?;
        let created_at: i64 = row.get(7)?;
        Ok(AgingRow {
            credit_id: row.get(0)?,
            customer_id: row.get(1)?,
            name: row.get(2)?,
            pending: principal - paid + adj,
            due_date: first_due.unwrap_or(created_at + 15 * DAY_MS),
        })
    })?;
    let all = rows.collect::<rusqlite::Result<Vec<AgingRow>>>()?;
    Ok(all.into_iter().filter(|r| r.pending > 0).collect())
}

/// Antigüedad de saldos de créditos (aging) agrupado en cubos de vencimiento (TS.1, B25, R41-R46).
pub fn credit_aging(conn: &Connection, now_ms: i64) -> Result<Value> {
    let mut buckets = [0i64; 5];
    let mut customers_breakdown: Vec<Value> = Vec::new();

    for row in open_credits_with_balance(conn)? {
        let overdue_days = if now_ms > row.due_date {
            (now_ms - row.due_date) / DAY_MS
        } else {
            0
        };
        buckets[aging_bucket(overdue_days)] += row.pending;
        customers_breakdown.push(json!({
            "creditId": row.credit_id,
            "customerId": row.customer_id,
            "customerName": row.name,
            "pendingCents": row.pending,
            "overdueDays": overdue_days,
            "dueDate": row.due_date,
        }));
    }

    Ok(json!({
        "currentCents": buckets[0],
        "days1To30Cents": buckets[1],
        "days31To60Cents": buckets[2],
        "days61To90Cents": buckets[3],
        "days90PlusCents": buckets[4],
        "totalPendingCents": buckets.iter().sum::<i64>(),
        "customers": customers_breakdown,
    }))
}

#[cfg(test)]
mod aging_tests {
    use super::aging_bucket;

    #[test]
    fn los_cubos_de_antiguedad_cambian_en_30_60_y_90_dias() {
        let esperado = [
            (0, 0),
            (1, 1),
            (30, 1),
            (31, 2),
            (60, 2),
            (61, 3),
            (90, 3),
            (91, 4),
            (400, 4),
        ];
        for (dias, cubo) in esperado {
            assert_eq!(aging_bucket(dias), cubo, "{dias} días");
        }
    }
}
