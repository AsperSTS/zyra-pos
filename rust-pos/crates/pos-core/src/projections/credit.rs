//! Proyección de créditos, pagos y préstamos.

use rusqlite::{params, Connection};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::model::Event;

/// Cuotas del calendario del crédito; cada una con id `credito:número` para que repetir el evento no duplique.
fn insert_installments(conn: &Connection, credit_id: &str, p: &Value) -> Result<()> {
    let Some(insts) = p.get("installments").and_then(Value::as_array) else {
        return Ok(());
    };
    for inst in insts {
        let num = inst
            .get("installment_num")
            .and_then(Value::as_i64)
            .unwrap_or(1);
        let due = inst.get("due_date").and_then(Value::as_i64);
        let amt = inst
            .get("amount_cents")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let inst_id = format!("{}:{}", credit_id, num);
        conn.execute(
            "INSERT OR IGNORE INTO credit_installments (id, credit_id, installment_num, due_date, amount_cents, status)
             VALUES (?1, ?2, ?3, ?4, ?5, 'pending')",
            params![inst_id, credit_id, num, due, amt],
        )?;
    }
    Ok(())
}

pub fn apply_credit_opened(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let credit_id = p
        .get("credit_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta credit_id"))?;
    let customer_id = p
        .get("customer_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta customer_id"))?;
    let sale_id = p.get("sale_id").and_then(Value::as_str);
    let term_type = p
        .get("term_type")
        .and_then(Value::as_str)
        .unwrap_or("flexible");
    let principal = p
        .get("principal_cents")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let down_payment = p
        .get("down_payment_cents")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let installments_count = p
        .get("installments_count")
        .and_then(Value::as_u64)
        .unwrap_or(1) as u32;
    let frequency = p
        .get("frequency")
        .and_then(Value::as_str)
        .unwrap_or("quincenal");
    let item_desc = p
        .get("item_description")
        .and_then(Value::as_str)
        .unwrap_or("");
    let notes = p.get("notes").and_then(Value::as_str).unwrap_or("");

    conn.execute(
        "INSERT OR IGNORE INTO credits
            (credit_id, customer_id, sale_id, term_type, principal_cents, down_payment_cents,
             installments_count, frequency, item_description, notes, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            credit_id,
            customer_id,
            sale_id,
            term_type,
            principal,
            down_payment,
            installments_count,
            frequency,
            item_desc,
            notes,
            event.created_at,
            event.device_id
        ],
    )?;

    insert_installments(conn, credit_id, p)?;

    Ok(())
}

pub fn apply_credit_payment(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let payment_id = p
        .get("payment_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta payment_id"))?;
    let credit_id = p
        .get("credit_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta credit_id"))?;
    let customer_id = p
        .get("customer_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta customer_id"))?;
    let amount = p.get("amount_cents").and_then(Value::as_i64).unwrap_or(0);
    let session_id = p.get("cash_session_id").and_then(Value::as_str);
    let method = p
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("efectivo");
    let note = p.get("note").and_then(Value::as_str).unwrap_or("");

    conn.execute(
        "INSERT OR IGNORE INTO credit_payments
            (payment_id, credit_id, customer_id, amount_cents, cash_session_id, method, note, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![payment_id, credit_id, customer_id, amount, session_id, method, note, event.created_at, event.device_id],
    )?;
    Ok(())
}

pub fn apply_credit_adjusted(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let adj_id = p
        .get("adjustment_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta adjustment_id"))?;
    let credit_id = p
        .get("credit_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta credit_id"))?;
    let customer_id = p
        .get("customer_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta customer_id"))?;
    let delta = p.get("delta_cents").and_then(Value::as_i64).unwrap_or(0);
    let reason = p.get("reason").and_then(Value::as_str).unwrap_or("");

    conn.execute(
        "INSERT OR IGNORE INTO credit_adjustments
            (adjustment_id, credit_id, customer_id, delta_cents, reason, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            adj_id,
            credit_id,
            customer_id,
            delta,
            reason,
            event.created_at,
            event.device_id
        ],
    )?;
    Ok(())
}

pub fn apply_legacy_loan_granted(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let id = p
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta loan id"))?;
    let customer_id = p
        .get("customer_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta customer_id"))?;
    let amount = p.get("amount_cents").and_then(Value::as_i64).unwrap_or(0);
    let due_at = p.get("due_at").and_then(Value::as_i64);
    let note = p.get("note").and_then(Value::as_str).unwrap_or("");
    let from_cash = p.get("from_cash").and_then(Value::as_bool).unwrap_or(false) as i64;

    conn.execute(
        "INSERT OR IGNORE INTO loans
            (id, customer_id, amount_cents, due_at, note, created_at, device_id, from_cash)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            id,
            customer_id,
            amount,
            due_at,
            note,
            event.created_at,
            event.device_id,
            from_cash
        ],
    )?;
    Ok(())
}

pub fn apply_legacy_loan_payment(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let id = p
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta payment id"))?;
    let loan_id = p
        .get("loan_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta loan_id"))?;
    let amount = p.get("amount_cents").and_then(Value::as_i64).unwrap_or(0);
    let method = p
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("efectivo");
    let note = p.get("note").and_then(Value::as_str).unwrap_or("");

    conn.execute(
        "INSERT OR IGNORE INTO loan_payments
            (id, loan_id, amount_cents, method, note, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            id,
            loan_id,
            amount,
            method,
            note,
            event.created_at,
            event.device_id
        ],
    )?;
    Ok(())
}

pub fn apply_legacy_payment_received(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let id = p
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta payment id"))?;
    let customer_id = p
        .get("customer_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::msg("falta customer_id"))?;
    let sale_id = p.get("sale_id").and_then(Value::as_str);
    let amount = p.get("amount_cents").and_then(Value::as_i64).unwrap_or(0);
    let method = p
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("efectivo");
    let note = p.get("note").and_then(Value::as_str).unwrap_or("");

    conn.execute(
        "INSERT OR IGNORE INTO payments
            (id, customer_id, sale_id, amount_cents, method, note, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            id,
            customer_id,
            sale_id,
            amount,
            method,
            note,
            event.created_at,
            event.device_id
        ],
    )?;
    Ok(())
}
