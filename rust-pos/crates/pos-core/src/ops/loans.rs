//! Operaciones de créditos, préstamos y clientes (R24, R40–R46).
//!
//! Submodulo en proceso de unificación con `ops::credits` (B25, TS.1).

use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::{self, Actor, Permission};
use crate::error::{CoreError, Result};
use crate::events::payloads::{
    CustomerUpsertedPayload, LoanGrantedPayload, LoanPaymentPayload, PaymentReceivedPayload,
};
use crate::events::{EventKind, NewEvent};
use crate::money::Cents;
use crate::ops::cash::{cash_effect, open_session, CASH_MOVE_IN, CASH_MOVE_OUT};
use crate::store::Store;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CustomerInput {
    pub id: Option<String>,
    pub name: String,
    pub phone: Option<String>,
    pub note: Option<String>,
    #[serde(default)]
    pub tax_id: Option<String>,
    #[serde(default)]
    pub tax_name: Option<String>,
    #[serde(default)]
    pub tax_zip: Option<String>,
    #[serde(default)]
    pub tax_regime: Option<String>,
}

pub fn upsert_customer(actor: &Actor, store: &mut Store, input: CustomerInput) -> Result<Value> {
    auth::require(actor, Permission::Vender, store.clock.now_ms())?;

    if input.name.trim().is_empty() {
        return Err(CoreError::msg("El cliente necesita un nombre."));
    }
    let id = input.id.unwrap_or_else(|| Uuid::now_v7().to_string());
    let payload = CustomerUpsertedPayload {
        customer_id: id.clone(),
        name: input.name.trim().to_string(),
        phone: input.phone,
        credit_limit_cents: Cents(0),
        has_credit: false,
        tax_id: input.tax_id,
        tax_name: input.tax_name,
        tax_zip: input.tax_zip,
        tax_regime: input.tax_regime,
        note: input.note,
    };

    store.emit_batch(
        Some(&actor.user_id),
        vec![NewEvent {
            kind: EventKind::CustomerUpserted.into(),
            payload: serde_json::to_value(payload)?,
        }],
    )?;

    Ok(json!({"id": id}))
}

pub fn add_payment(
    actor: &Actor,
    store: &mut Store,
    customer_id: &str,
    amount_cents: i64,
    method: &str,
    note: &str,
) -> Result<Value> {
    auth::require(actor, Permission::CobrarFiado, store.clock.now_ms())?;

    if amount_cents <= 0 {
        return Err(CoreError::msg("El abono debe ser mayor que cero."));
    }
    let exists: i64 = store.conn.query_row(
        "SELECT COUNT(*) FROM customers WHERE id = ?1",
        params![customer_id],
        |row| row.get(0),
    )?;
    if exists == 0 {
        return Err(CoreError::msg("El cliente no existe."));
    }

    let now = store.clock.now_ms();
    let payment_id = Uuid::now_v7().to_string();
    let open_sess = open_session(store)?;
    let cash_session_id = open_sess.as_ref().map(|(id, _, _)| id.clone());

    let payload = PaymentReceivedPayload {
        id: payment_id.clone(),
        customer_id: customer_id.to_string(),
        sale_id: None,
        amount_cents: Cents(amount_cents),
        method: method.to_string(),
        cash_session_id,
        note: note.to_string(),
        created_at: now,
        device_id: store.device_id.clone(),
    };

    let mut events = vec![NewEvent {
        kind: EventKind::PaymentReceived.into(),
        payload: serde_json::to_value(payload)?,
    }];

    // R40: Abonos en efectivo entran a la caja solos en la misma transacción
    if method == "efectivo" {
        if let Some((session_id, _, _)) = open_sess {
            events.push(cash_effect(
                &session_id,
                amount_cents,
                CASH_MOVE_IN,
                &format!("Abono de cliente: {customer_id}"),
            )?);
        }
    }

    store.emit_batch(Some(&actor.user_id), events)?;
    Ok(json!({"id": payment_id}))
}

/// Id de la caja abierta si el dinero entra o sale de caja; error si hace falta y no hay.
fn cash_session_if(store: &Store, uses_cash: bool) -> Result<Option<String>> {
    if !uses_cash {
        return Ok(None);
    }
    let session = open_session(store)?.ok_or_else(|| CoreError::msg("No hay caja abierta."))?;
    Ok(Some(session.0))
}

fn customer_name(store: &Store, customer_id: &str) -> Result<String> {
    store
        .conn
        .query_row(
            "SELECT name FROM customers WHERE id = ?1",
            params![customer_id],
            |row| row.get(0),
        )
        .optional()?
        .ok_or_else(|| CoreError::msg("El cliente no existe."))
}

#[deprecated(note = "Usar ops::credits::create_loan_credit en su lugar")]
pub fn grant_loan(
    actor: &Actor,
    store: &mut Store,
    customer_id: &str,
    amount_cents: i64,
    due_at: Option<i64>,
    note: &str,
    from_cash: bool,
) -> Result<Value> {
    auth::require(actor, Permission::CrearCredito, store.clock.now_ms())?;

    if amount_cents <= 0 {
        return Err(CoreError::msg("El préstamo debe ser mayor que cero."));
    }
    let customer_name = customer_name(store, customer_id)?;

    let session = cash_session_if(store, from_cash)?;

    let loan_id = Uuid::now_v7().to_string();
    let now = store.clock.now_ms();

    let payload = LoanGrantedPayload {
        id: loan_id.clone(),
        customer_id: customer_id.to_string(),
        amount_cents: Cents(amount_cents),
        due_at,
        note: note.to_string(),
        from_cash,
        cash_session_id: session.clone(),
        created_at: now,
        device_id: store.device_id.clone(),
    };

    let mut events = vec![NewEvent {
        kind: EventKind::LoanGranted.into(),
        payload: serde_json::to_value(payload)?,
    }];

    // R40: Si sale de caja, se emite el movimiento de caja en la misma transacción
    if let Some(session_id) = session {
        events.push(cash_effect(
            &session_id,
            amount_cents,
            CASH_MOVE_OUT,
            &format!("Préstamo a {customer_name}"),
        )?);
    }

    store.emit_batch(Some(&actor.user_id), events)?;
    Ok(json!({"id": loan_id}))
}

/// Cliente y saldo pendiente del préstamo; rechaza abonos que no caben en el saldo.
fn loan_balance_for_payment(
    store: &Store,
    loan_id: &str,
    amount_cents: i64,
) -> Result<(String, i64)> {
    let (amount, customer_name, paid): (i64, String, i64) = store
        .conn
        .query_row(
            "SELECT l.amount_cents, c.name,
                    COALESCE((SELECT SUM(p.amount_cents) FROM loan_payments p WHERE p.loan_id = l.id), 0)
             FROM loans l JOIN customers c ON c.id = l.customer_id WHERE l.id = ?1",
            params![loan_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| CoreError::msg("El préstamo no existe."))?;
    let balance = amount - paid;
    if balance <= 0 {
        return Err(CoreError::msg("Este préstamo ya está liquidado."));
    }
    if amount_cents > balance {
        return Err(CoreError::msg(format!(
            "El abono es mayor al saldo pendiente ({}).",
            balance
        )));
    }
    Ok((customer_name, balance))
}

#[deprecated(note = "Usar ops::credits::add_credit_payment en su lugar")]
pub fn add_loan_payment(
    actor: &Actor,
    store: &mut Store,
    loan_id: &str,
    amount_cents: i64,
    method: &str,
    note: &str,
    to_cash: bool,
) -> Result<Value> {
    auth::require(actor, Permission::CobrarFiado, store.clock.now_ms())?;

    if amount_cents <= 0 {
        return Err(CoreError::msg("El abono debe ser mayor que cero."));
    }
    let (customer_name, balance) = loan_balance_for_payment(store, loan_id, amount_cents)?;

    let session = cash_session_if(store, to_cash)?;

    let payment_id = Uuid::now_v7().to_string();
    let now = store.clock.now_ms();

    let payload = LoanPaymentPayload {
        id: payment_id.clone(),
        loan_id: loan_id.to_string(),
        amount_cents: Cents(amount_cents),
        method: method.to_string(),
        note: note.to_string(),
        cash_session_id: session.clone(),
        created_at: now,
        device_id: store.device_id.clone(),
    };

    let mut events = vec![NewEvent {
        kind: EventKind::LoanPayment.into(),
        payload: serde_json::to_value(payload)?,
    }];

    // R40: Si entra a caja, el movimiento se registra en la misma transacción
    if let Some(session_id) = session {
        events.push(cash_effect(
            &session_id,
            amount_cents,
            CASH_MOVE_IN,
            &format!("Abono de préstamo: {customer_name}"),
        )?);
    }

    store.emit_batch(Some(&actor.user_id), events)?;
    Ok(json!({"id": payment_id, "balance_cents": balance - amount_cents}))
}
