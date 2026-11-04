//! Consultas de lectura para préstamos y abonos.

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::error::Result;

/// Estado de un préstamo, calculado a partir del saldo y la fecha de vencimiento.
pub fn loan_status(
    amount_cents: i64,
    paid_cents: i64,
    due_at: Option<i64>,
    now: i64,
) -> &'static str {
    if amount_cents - paid_cents <= 0 {
        "liquidado"
    } else if due_at.is_some_and(|due| due < now) {
        "vencido"
    } else {
        "vigente"
    }
}

#[allow(clippy::too_many_arguments)]
fn loan_json(
    id: String,
    customer_id: String,
    customer_name: String,
    amount_cents: i64,
    paid_cents: i64,
    due_at: Option<i64>,
    note: String,
    created_at: i64,
    from_cash: bool,
    now: i64,
) -> Value {
    let balance = (amount_cents - paid_cents).max(0);
    let progress = if amount_cents > 0 {
        (paid_cents.min(amount_cents) * 100) / amount_cents
    } else {
        100
    };
    json!({
        "id": id,
        "customer_id": customer_id,
        "customer_name": customer_name,
        "amount_cents": amount_cents,
        "paid_cents": paid_cents,
        "balance_cents": balance,
        "progress_pct": progress,
        "due_at": due_at,
        "note": note,
        "created_at": created_at,
        "from_cash": from_cash,
        "status": loan_status(amount_cents, paid_cents, due_at, now),
    })
}

/// Préstamos, opcionalmente de un solo cliente. Los vencidos van primero.
pub fn list_loans(conn: &Connection, customer_id: Option<&str>, now: i64) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT l.id, l.customer_id, c.name, l.amount_cents, l.due_at, l.note, l.created_at, l.from_cash,
            COALESCE((SELECT SUM(p.amount_cents) FROM loan_payments p WHERE p.loan_id = l.id), 0)
         FROM loans l JOIN customers c ON c.id = l.customer_id
         WHERE (?1 IS NULL OR l.customer_id = ?1)
         ORDER BY l.created_at DESC",
    )?;
    let rows = stmt.query_map(params![customer_id], |row| {
        Ok(loan_json(
            row.get(0)?,
            row.get(1)?,
            row.get(2)?,
            row.get(3)?,
            row.get(8)?,
            row.get(4)?,
            row.get(5)?,
            row.get(6)?,
            row.get::<_, i64>(7)? != 0,
            now,
        ))
    })?;
    let mut out: Vec<Value> = rows.collect::<rusqlite::Result<_>>()?;
    out.sort_by_key(|loan| if loan["status"] == "vencido" { 0 } else { 1 });
    Ok(out)
}

/// Un préstamo con sus abonos, en orden cronológico.
pub fn loan_detail(conn: &Connection, id: &str, now: i64) -> Result<Option<Value>> {
    let head = conn
        .query_row(
            "SELECT l.id, l.customer_id, c.name, l.amount_cents, l.due_at, l.note, l.created_at, l.from_cash,
                COALESCE((SELECT SUM(p.amount_cents) FROM loan_payments p WHERE p.loan_id = l.id), 0)
             FROM loans l JOIN customers c ON c.id = l.customer_id WHERE l.id = ?1",
            params![id],
            |row| {
                Ok(loan_json(
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(8)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get::<_, i64>(7)? != 0,
                    now,
                ))
            },
        )
        .optional()?;
    let Some(mut loan) = head else {
        return Ok(None);
    };
    let mut stmt = conn.prepare(
        "SELECT id, amount_cents, method, note, created_at FROM loan_payments
         WHERE loan_id = ?1 ORDER BY created_at ASC",
    )?;
    let payments: Vec<Value> = stmt
        .query_map(params![id], |row| {
            Ok(json!({
                "id": row.get::<_, String>(0)?,
                "amount_cents": row.get::<_, i64>(1)?,
                "method": row.get::<_, String>(2)?,
                "note": row.get::<_, String>(3)?,
                "created_at": row.get::<_, i64>(4)?,
            }))
        })?
        .collect::<rusqlite::Result<_>>()?;
    loan["payments"] = json!(payments);
    Ok(Some(loan))
}

/// Resumen para el encabezado de la pantalla de préstamos.
pub fn loan_totals(conn: &Connection, now: i64) -> Result<Value> {
    let loans = list_loans(conn, None, now)?;
    let mut outstanding = 0i64;
    let (mut active, mut overdue) = (0usize, 0usize);
    for loan in &loans {
        match loan["status"].as_str() {
            Some("vigente") => active += 1,
            Some("vencido") => {
                active += 1;
                overdue += 1;
            }
            _ => {}
        }
        outstanding += loan["balance_cents"].as_i64().unwrap_or(0);
    }
    Ok(json!({
        "outstanding_cents": outstanding,
        "active": active,
        "overdue": overdue,
    }))
}
