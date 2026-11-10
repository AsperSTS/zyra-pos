//! Cancelación de un pedido y devolución del anticipo (R68, D11).

use uuid::Uuid;

use crate::auth::{self, Actor, Permission};
use crate::dto::{CancelOrderInput, OrderDetail};
use crate::error::{CoreError, Result};
use crate::events::payloads::{
    CashMovedPayload, CreditOpenedPayload, CreditPaymentPayload, OrderCancelledPayload,
};
use crate::events::{EventKind, NewEvent};
use crate::money::Cents;
use crate::ops::cash::{open_session, CASH_MOVE_OUT};
use crate::queries::get_order;
use crate::store::Store;

use super::check_device;

/// El pedido se cancela y el anticipo se devuelve en efectivo (sale de la caja abierta, si hay).
fn cancel_refunding_cash(
    order: &OrderDetail,
    reason: String,
    session_id: Option<&str>,
    now: i64,
) -> Result<Vec<NewEvent>> {
    let dep = order.deposit_cents;
    let mut batch = vec![NewEvent {
        kind: EventKind::OrderCancelled.into(),
        payload: serde_json::to_value(&OrderCancelledPayload {
            order_id: order.id.clone(),
            cancelled_at: now,
            reason,
            refund_amount_cents: Cents(dep),
        })?,
    }];
    if let (true, Some(sid)) = (dep > 0, session_id) {
        batch.push(NewEvent {
            kind: EventKind::CashMoved.into(),
            payload: serde_json::to_value(CashMovedPayload {
                move_id: format!("cm_{}", Uuid::now_v7()),
                session_id: sid.to_string(),
                kind: CASH_MOVE_OUT.to_string(),
                amount_cents: Cents(dep),
                reason: format!("Devolución anticipo pedido {}", order.id),
                authorized_by: None,
            })?,
        });
    }
    Ok(batch)
}

/// El pedido se cancela y el anticipo queda como saldo a favor del cliente (un crédito ya abonado).
fn cancel_leaving_credit(order: &OrderDetail, reason: String, now: i64) -> Result<Vec<NewEvent>> {
    let dep = order.deposit_cents;
    let mut batch = vec![NewEvent {
        kind: EventKind::OrderCancelled.into(),
        payload: serde_json::to_value(&OrderCancelledPayload {
            order_id: order.id.clone(),
            cancelled_at: now,
            reason: format!("{} (saldo a favor)", reason),
            refund_amount_cents: Cents(0),
        })?,
    }];
    if dep > 0 {
        let credit_id = Uuid::now_v7().to_string();
        batch.push(NewEvent {
            kind: EventKind::CreditOpened.into(),
            payload: serde_json::to_value(CreditOpenedPayload {
                credit_id: credit_id.clone(),
                customer_id: order.customer_id.clone(),
                sale_id: None,
                term_type: "flexible".to_string(),
                principal_cents: Cents(0),
                down_payment_cents: Cents(dep),
                installments_count: 1,
                frequency: "quincenal".to_string(),
                item_description: format!("Saldo a favor por cancelación pedido {}", order.id),
                notes: reason.to_string(),
                installments: Vec::new(),
            })?,
        });
        batch.push(NewEvent {
            kind: EventKind::CreditPayment.into(),
            payload: serde_json::to_value(CreditPaymentPayload {
                payment_id: Uuid::now_v7().to_string(),
                credit_id,
                customer_id: order.customer_id.clone(),
                amount_cents: Cents(dep),
                cash_session_id: None,
                method: "anticipo".to_string(),
                note: format!("Abono saldo a favor cancelación pedido {}", order.id),
            })?,
        });
    }
    Ok(batch)
}

fn build_cancel_events(
    order: &OrderDetail,
    refund_cash: bool,
    reason: String,
    session_id: Option<&str>,
    now: i64,
) -> Result<Vec<NewEvent>> {
    if refund_cash {
        cancel_refunding_cash(order, reason, session_id, now)
    } else {
        cancel_leaving_credit(order, reason, now)
    }
}

pub fn cancel_order(actor: &Actor, store: &mut Store, input: CancelOrderInput) -> Result<()> {
    auth::require(actor, Permission::Vender, store.clock.now_ms())?;
    check_device(store)?;

    let order = get_order(&store.conn, &input.order_id)?
        .ok_or_else(|| CoreError::msg("El pedido especificado no existe."))?;

    if order.status != "pending" && order.status != "ready" {
        return Err(CoreError::msg(format!(
            "No se puede cancelar un pedido en estado '{}'.",
            order.status
        )));
    }

    let session = open_session(store)?;
    let session_id_ref = session.as_ref().map(|(s, _, _)| s.as_str());
    let batch = build_cancel_events(
        &order,
        input.refund_cash,
        input.reason,
        session_id_ref,
        store.clock.now_ms(),
    )?;

    store.emit_batch(Some(&actor.user_id), batch)?;
    Ok(())
}
