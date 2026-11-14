//! Abonos a un crédito y cierre cuando se liquida (R40).

use serde_json::{json, Value};
use uuid::Uuid;

use super::*;
use crate::auth::{self, Actor, Permission};
use crate::error::{CoreError, Result};
use crate::events::payloads::{CashMovedPayload, CreditPaymentPayload};
use crate::events::{EventKind, NewEvent};
use crate::money::{fmt_money, Cents};
use crate::ops::cash::{open_session, CASH_MOVE_IN};
use crate::queries::credits::credit_detail;
use crate::store::Store;

fn build_payment_batch(
    store: &mut Store,
    input: &CreditPaymentInput,
    cust_id: &str,
    payment_id: &str,
    method: &str,
) -> Result<Vec<NewEvent>> {
    let mut batch = Vec::new();
    let mut session_id = None;

    if method == "efectivo" {
        let session = open_session(store)?
            .ok_or_else(|| CoreError::msg("No hay caja abierta para recibir el abono."))?;
        session_id = Some(session.0.clone());
        batch.push(NewEvent {
            kind: EventKind::CashMoved.into(),
            payload: serde_json::to_value(CashMovedPayload {
                move_id: format!("cm_{}", Uuid::now_v7()),
                session_id: session.0,
                kind: CASH_MOVE_IN.to_string(),
                amount_cents: Cents(input.amount_cents),
                reason: format!("Abono al crédito {}", input.credit_id),
                authorized_by: None,
            })?,
        });
    }

    batch.insert(
        0,
        NewEvent {
            kind: EventKind::CreditPayment.into(),
            payload: serde_json::to_value(CreditPaymentPayload {
                payment_id: payment_id.to_string(),
                credit_id: input.credit_id.clone(),
                customer_id: cust_id.to_string(),
                amount_cents: Cents(input.amount_cents),
                cash_session_id: session_id,
                method: method.to_string(),
                note: input.note.clone().unwrap_or_default(),
            })?,
        },
    );
    Ok(batch)
}

pub fn add_credit_payment(
    actor: &Actor,
    store: &mut Store,
    input: CreditPaymentInput,
) -> Result<Value> {
    auth::require(actor, Permission::CobrarFiado, store.clock.now_ms())?;

    if input.amount_cents <= 0 {
        return Err(CoreError::msg("El abono debe ser mayor a cero."));
    }

    let detail = credit_detail(&store.conn, &input.credit_id, store.clock.now_ms())?
        .ok_or_else(|| CoreError::msg("El crédito no existe."))?;

    let pending = detail["pendingCents"].as_i64().unwrap_or(0);
    if input.amount_cents > pending {
        return Err(CoreError::msg(format!(
            "El abono ({}) excede el saldo pendiente ({}).",
            fmt_money(input.amount_cents),
            fmt_money(pending)
        )));
    }

    let cust_id = detail["customerId"].as_str().unwrap_or("");
    let method = input
        .method
        .clone()
        .unwrap_or_else(|| "efectivo".to_string());
    let payment_id = format!("pay_{}", Uuid::now_v7());

    let batch = build_payment_batch(store, &input, cust_id, &payment_id, &method)?;
    store.emit_batch(Some(&actor.user_id), batch)?;

    let remaining = pending - input.amount_cents;
    Ok(json!({
        "paymentId": payment_id,
        "creditId": input.credit_id,
        "amountCents": input.amount_cents,
        "pendingCents": remaining,
        "isPaid": remaining == 0,
    }))
}

pub fn mark_credit_paid(
    actor: &Actor,
    store: &mut Store,
    credit_id: &str,
    method: Option<String>,
) -> Result<Value> {
    let detail = credit_detail(&store.conn, credit_id, store.clock.now_ms())?
        .ok_or_else(|| CoreError::msg("El crédito no existe."))?;

    let pending = detail["pendingCents"].as_i64().unwrap_or(0);
    if pending <= 0 {
        return Ok(json!({"creditId": credit_id, "alreadyPaid": true}));
    }

    add_credit_payment(
        actor,
        store,
        CreditPaymentInput {
            credit_id: credit_id.to_string(),
            amount_cents: pending,
            method,
            note: Some("Liquidación total".to_string()),
        },
    )
}
