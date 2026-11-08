//! Operaciones de créditos, fiados y préstamos (R41–R46).

use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::{self, Actor, Permission};
use crate::error::{CoreError, Result};
use crate::events::payloads::{
    CashMovedPayload, CreditInstallmentPayload, CreditOpenedPayload, CreditPaymentPayload,
};
use crate::events::{EventKind, NewEvent};
use crate::money::{split_installments, Cents};
use crate::ops::cash::{open_session, CASH_MOVE_IN, CASH_MOVE_OUT};
use crate::queries::credits::credit_detail;
use crate::store::Store;

pub fn today_iso_from_ms(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86400);
    let z = days + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = (z - era * 146097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

pub const TERM_FLEXIBLE: &str = "flexible";
pub const TERM_FIXED: &str = "plazos";
pub const TERM_LOAN: &str = "prestamo";

pub const FREQ_WEEKLY: &str = "semanal";
pub const FREQ_BIWEEKLY: &str = "quincenal";
pub const FREQ_MONTHLY: &str = "mensual";

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FlexibleCreditInput {
    pub customer_id: String,
    pub amount_cents: i64,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FixedCreditInput {
    pub customer_id: String,
    pub total_amount_cents: i64,
    pub installment_count: u32,
    pub frequency: Option<String>,
    pub down_payment_cents: Option<i64>,
    pub item_description: Option<String>,
    pub notes: Option<String>,
    pub first_due_date_ms: Option<i64>,
    pub sale_id: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct LoanCreditInput {
    pub customer_id: String,
    pub amount_cents: i64,
    pub notes: Option<String>,
    pub from_cash: bool,
    pub due_date_ms: Option<i64>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CreditPaymentInput {
    pub credit_id: String,
    pub amount_cents: i64,
    pub method: Option<String>,
    pub note: Option<String>,
}

pub fn create_flexible_credit(
    actor: &Actor,
    store: &mut Store,
    input: FlexibleCreditInput,
) -> Result<Value> {
    auth::require(actor, Permission::CrearFiado, store.clock.now_ms())?;

    if input.amount_cents <= 0 {
        return Err(CoreError::msg("El monto debe ser mayor a cero."));
    }
    verify_customer_exists(&store.conn, &input.customer_id)?;

    let credit_id = format!("crd_{}", Uuid::now_v7());
    let notes = input.notes.unwrap_or_default();

    let event = NewEvent {
        kind: EventKind::CreditOpened.into(),
        payload: serde_json::to_value(CreditOpenedPayload {
            credit_id: credit_id.clone(),
            customer_id: input.customer_id.clone(),
            sale_id: None,
            term_type: TERM_FLEXIBLE.to_string(),
            principal_cents: Cents(input.amount_cents),
            down_payment_cents: Cents(0),
            installments_count: 1,
            frequency: FREQ_BIWEEKLY.to_string(),
            item_description: String::new(),
            notes: notes.trim().to_string(),
            installments: Vec::new(),
        })?,
    };

    store.emit_batch(Some(&actor.user_id), vec![event])?;
    Ok(json!({"creditId": credit_id, "amountCents": input.amount_cents}))
}

fn build_installments(
    financed: i64,
    count: u32,
    freq: &str,
    start_date: i64,
) -> Result<Vec<CreditInstallmentPayload>> {
    let parts = split_installments(Cents(financed), count)?;
    let mut installments = Vec::with_capacity(parts.len());
    const DAY_MS: i64 = 86_400_000;

    for (idx, amt) in parts.into_iter().enumerate() {
        let step = idx as i64;
        let due_date = match freq {
            FREQ_WEEKLY => start_date + step * 7 * DAY_MS,
            FREQ_MONTHLY => start_date + step * 30 * DAY_MS,
            _ => start_date + step * 15 * DAY_MS,
        };
        installments.push(CreditInstallmentPayload {
            installment_num: (idx + 1) as i64,
            due_date,
            amount_cents: amt,
        });
    }
    Ok(installments)
}

pub fn create_fixed_credit(
    actor: &Actor,
    store: &mut Store,
    input: FixedCreditInput,
) -> Result<Value> {
    auth::require(actor, Permission::CrearCredito, store.clock.now_ms())?;

    if input.installment_count < 1 {
        return Err(CoreError::msg(
            "Un crédito a plazos necesita al menos un pago.",
        ));
    }
    if input.installment_count > 60 {
        return Err(CoreError::msg("Máximo 60 pagos."));
    }
    let freq = input.frequency.unwrap_or_else(|| FREQ_BIWEEKLY.to_string());
    if !matches!(freq.as_str(), FREQ_WEEKLY | FREQ_BIWEEKLY | FREQ_MONTHLY) {
        return Err(CoreError::msg(format!("Frecuencia desconocida: {}", freq)));
    }

    let down_payment = input.down_payment_cents.unwrap_or(0);
    if down_payment < 0 {
        return Err(CoreError::msg("El enganche no puede ser negativo."));
    }
    if down_payment >= input.total_amount_cents {
        return Err(CoreError::msg(
            "El enganche cubre el total: no hace falta crédito, es venta de contado.",
        ));
    }

    let financed = input.total_amount_cents - down_payment;
    verify_customer_exists(&store.conn, &input.customer_id)?;

    let credit_id = format!("crd_{}", Uuid::now_v7());
    let start_date = input
        .first_due_date_ms
        .unwrap_or_else(|| store.clock.now_ms());
    let installments = build_installments(financed, input.installment_count, &freq, start_date)?;

    let mut batch = vec![NewEvent {
        kind: EventKind::CreditOpened.into(),
        payload: serde_json::to_value(CreditOpenedPayload {
            credit_id: credit_id.clone(),
            customer_id: input.customer_id.clone(),
            sale_id: input.sale_id.clone(),
            term_type: TERM_FIXED.to_string(),
            principal_cents: Cents(financed),
            down_payment_cents: Cents(down_payment),
            installments_count: input.installment_count,
            frequency: freq,
            item_description: input.item_description.unwrap_or_default(),
            notes: input.notes.unwrap_or_default(),
            installments,
        })?,
    }];

    if down_payment > 0 {
        let session = open_session(store)?
            .ok_or_else(|| CoreError::msg("No hay caja abierta para recibir el enganche."))?;
        batch.push(NewEvent {
            kind: EventKind::CashMoved.into(),
            payload: serde_json::to_value(CashMovedPayload {
                move_id: format!("cm_{}", Uuid::now_v7()),
                session_id: session.0,
                kind: CASH_MOVE_IN.to_string(),
                amount_cents: Cents(down_payment),
                reason: format!("Enganche del crédito {}", credit_id),
                authorized_by: None,
            })?,
        });
    }

    store.emit_batch(Some(&actor.user_id), batch)?;
    Ok(json!({
        "creditId": credit_id,
        "principalCents": financed,
        "downPaymentCents": down_payment,
    }))
}

pub fn create_loan_credit(
    actor: &Actor,
    store: &mut Store,
    input: LoanCreditInput,
) -> Result<Value> {
    auth::require(actor, Permission::CrearCredito, store.clock.now_ms())?;

    if input.amount_cents <= 0 {
        return Err(CoreError::msg("El préstamo debe ser mayor a cero."));
    }
    let cust_name = verify_customer_exists(&store.conn, &input.customer_id)?;

    let credit_id = format!("crd_{}", Uuid::now_v7());
    let mut batch = vec![NewEvent {
        kind: EventKind::CreditOpened.into(),
        payload: serde_json::to_value(CreditOpenedPayload {
            credit_id: credit_id.clone(),
            customer_id: input.customer_id.clone(),
            sale_id: None,
            term_type: TERM_LOAN.to_string(),
            principal_cents: Cents(input.amount_cents),
            down_payment_cents: Cents(0),
            installments_count: 1,
            frequency: FREQ_BIWEEKLY.to_string(),
            item_description: String::new(),
            notes: input.notes.unwrap_or_default(),
            installments: Vec::new(),
        })?,
    }];

    if input.from_cash {
        let session = open_session(store)?
            .ok_or_else(|| CoreError::msg("No hay caja abierta para entregar el préstamo."))?;
        batch.push(NewEvent {
            kind: EventKind::CashMoved.into(),
            payload: serde_json::to_value(CashMovedPayload {
                move_id: format!("cm_{}", Uuid::now_v7()),
                session_id: session.0,
                kind: CASH_MOVE_OUT.to_string(),
                amount_cents: Cents(input.amount_cents),
                reason: format!("Préstamo a {}", cust_name),
                authorized_by: None,
            })?,
        });
    }

    store.emit_batch(Some(&actor.user_id), batch)?;
    Ok(json!({"creditId": credit_id, "amountCents": input.amount_cents}))
}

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
            input.amount_cents, pending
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

fn verify_customer_exists(conn: &rusqlite::Connection, cust_id: &str) -> Result<String> {
    let name: Option<String> = conn
        .query_row(
            "SELECT name FROM customers WHERE id = ?1",
            params![cust_id],
            |r| r.get(0),
        )
        .rusqlite_to_core()?;
    match name {
        Some(n) => Ok(n),
        None => Err(CoreError::msg("El cliente no existe.")),
    }
}

trait ToCoreResult<T> {
    fn rusqlite_to_core(self) -> Result<Option<T>>;
}

impl<T> ToCoreResult<T> for std::result::Result<T, rusqlite::Error> {
    fn rusqlite_to_core(self) -> Result<Option<T>> {
        match self {
            Ok(v) => Ok(Some(v)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(CoreError::Sqlite(e)),
        }
    }
}
