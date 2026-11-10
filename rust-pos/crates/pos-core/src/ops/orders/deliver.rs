//! Entrega y cobro del saldo de un pedido (R68–R70).

use rusqlite::params;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::{self, Actor, Permission};
use crate::dto::{DeliverOrderInput, OrderDetail};
use crate::error::{CoreError, Result};
use crate::events::payloads::{
    CashMovedPayload, OrderDeliveredPayload, SaleCompletedPayload, SaleItemPayload,
    SalePaymentPayload,
};
use crate::events::{EventKind, NewEvent};
use crate::model::Event;
use crate::money::{Cents, Milli};
use crate::ops::cash::{open_session, CASH_MOVE_IN};
use crate::queries::get_order;
use crate::store::Store;

use super::check_device;

fn build_delivery_sale_items(store: &Store, order: &OrderDetail) -> Vec<SaleItemPayload> {
    order
        .items
        .iter()
        .map(|item| {
            let (code, unit, cost) = if let Some(ref pid) = item.product_id {
                store
                    .conn
                    .query_row(
                        "SELECT barcode, unit, cost_cents FROM products WHERE id = ?1",
                        params![pid],
                        |r| {
                            Ok((
                                r.get::<_, String>(0)?,
                                r.get::<_, String>(1)?,
                                r.get::<_, Option<i64>>(2)?,
                            ))
                        },
                    )
                    .unwrap_or_else(|_| ("".into(), "PZA".into(), None))
            } else {
                ("".into(), "PZA".into(), None)
            };

            SaleItemPayload {
                item_id: Uuid::now_v7().to_string(),
                product_id: item.product_id.clone(),
                code,
                name: item.name.clone(),
                unit,
                qty: Milli(item.qty_milli),
                list_price: Cents(item.unit_price_cents),
                unit_price: Cents(item.unit_price_cents),
                unit_cost: cost.map(Cents),
                discount: Cents(0),
                subtotal: Cents(item.subtotal_cents),
                price_override_reason: None,
                promo_id: None,
                tax_rate_bp: None,
            }
        })
        .collect()
}

fn build_delivery_payments(
    order: &OrderDetail,
    rem_cents: i64,
    input: &DeliverOrderInput,
) -> Result<(Vec<SalePaymentPayload>, i64)> {
    let mut sale_payments = Vec::new();
    let mut cash_paid = 0i64;

    if order.deposit_cents > 0 {
        sale_payments.push(SalePaymentPayload {
            method: "anticipo".into(),
            amount: Cents(order.deposit_cents),
            reference: Some(format!("Anticipo pedido {}", order.id)),
        });
    }

    if rem_cents > 0 {
        if let Some(ref parts) = input.payments {
            let mut sum = 0i64;
            for p in parts {
                sum += p.amount_cents;
                if p.method == "efectivo" {
                    cash_paid += p.amount_cents;
                }
                sale_payments.push(SalePaymentPayload {
                    method: p.method.clone(),
                    amount: Cents(p.amount_cents),
                    reference: p.reference.clone(),
                });
            }
            if sum < rem_cents {
                return Err(CoreError::msg(
                    "El pago proporcionado no cubre el saldo pendiente.",
                ));
            }
        } else {
            let method = &input.payment_method;
            if method == "efectivo" {
                cash_paid = rem_cents;
            }
            sale_payments.push(SalePaymentPayload {
                method: method.clone(),
                amount: Cents(rem_cents),
                reference: None,
            });
        }
    }

    Ok((sale_payments, cash_paid))
}

fn build_delivery_events(
    order: &OrderDetail,
    sale_id: &str,
    sale_payload: &SaleCompletedPayload,
    cash_paid: i64,
    session_id: Option<&str>,
    note: Option<String>,
    now: i64,
) -> Result<Vec<NewEvent>> {
    let mut batch = vec![
        NewEvent {
            kind: EventKind::OrderDelivered.into(),
            payload: serde_json::to_value(&OrderDeliveredPayload {
                order_id: order.id.clone(),
                delivered_at: now,
                sale_id: Some(sale_id.to_string()),
                note,
            })?,
        },
        NewEvent {
            kind: EventKind::SaleCompleted.into(),
            payload: serde_json::to_value(sale_payload)?,
        },
    ];
    if cash_paid > 0 {
        if let Some(sid) = session_id {
            batch.push(NewEvent {
                kind: EventKind::CashMoved.into(),
                payload: serde_json::to_value(CashMovedPayload {
                    move_id: format!("cm_{}", Uuid::now_v7()),
                    session_id: sid.to_string(),
                    kind: CASH_MOVE_IN.to_string(),
                    amount_cents: Cents(cash_paid),
                    reason: format!("Liquidación pedido {}", order.id),
                    authorized_by: None,
                })?,
            });
        }
    }
    Ok(batch)
}

/// El pedido a entregar: debe existir y seguir pendiente o listo.
fn load_deliverable(store: &Store, order_id: &str) -> Result<OrderDetail> {
    let order = get_order(&store.conn, order_id)?
        .ok_or_else(|| CoreError::msg("El pedido especificado no existe."))?;
    if order.status != "pending" && order.status != "ready" {
        return Err(CoreError::msg(format!(
            "No se puede entregar un pedido en estado '{}'.",
            order.status
        )));
    }
    Ok(order)
}

/// La venta que nace de la entrega: el total del pedido, cobrado en efectivo en la caja abierta.
fn delivery_sale_payload(
    store: &Store,
    order: &OrderDetail,
    sale_id: &str,
    session_id: Option<&str>,
    cash_paid: i64,
    note: &Option<String>,
    payments: &[SalePaymentPayload],
) -> Result<SaleCompletedPayload> {
    let items = build_delivery_sale_items(store, order);
    Ok(SaleCompletedPayload {
        sale: json!({
            "id": sale_id,
            // B13, R26: folio vacío para que el almacén asigne el consecutivo de 5 dígitos.
            "folio": "",
            "sale_number": 0,
            "device_id": store.device_id,
            "cash_session_id": session_id,
            "customer_id": order.customer_id,
            "order_id": order.id,
            "subtotal_cents": order.total_cents,
            "discount_cents": 0,
            "total_cents": order.total_cents,
            "paid_cents": cash_paid,
            "change_cents": 0,
            "payment_method": "efectivo",
            "note": note,
            "status": "cerrada",
        }),
        items: items
            .iter()
            .map(serde_json::to_value)
            .collect::<std::result::Result<Vec<_>, _>>()?,
        payments: payments
            .iter()
            .map(serde_json::to_value)
            .collect::<std::result::Result<Vec<_>, _>>()?,
    })
}

/// Folio que el almacén asignó a la venta de la entrega.
fn delivery_folio(emitted: &[Event]) -> String {
    emitted
        .iter()
        .find(|e| e.kind == EventKind::SaleCompleted.as_str())
        .and_then(|e| {
            e.payload
                .get("sale")
                .and_then(|s| s.get("folio"))
                .or_else(|| e.payload.get("folio"))
                .and_then(Value::as_str)
        })
        .unwrap_or("")
        .to_string()
}

pub fn deliver_order(actor: &Actor, store: &mut Store, input: DeliverOrderInput) -> Result<Value> {
    auth::require(actor, Permission::Vender, store.clock.now_ms())?;
    check_device(store)?;

    let order = load_deliverable(store, &input.order_id)?;
    let (sale_payments, cash_paid) = build_delivery_payments(&order, order.balance_cents, &input)?;
    let sale_id = Uuid::now_v7().to_string();
    let session = open_session(store)?;
    let session_id = session.as_ref().map(|(s, _, _)| s.as_str());

    let sale_payload = delivery_sale_payload(
        store,
        &order,
        &sale_id,
        session_id,
        cash_paid,
        &input.note,
        &sale_payments,
    )?;
    let batch = build_delivery_events(
        &order,
        &sale_id,
        &sale_payload,
        cash_paid,
        session_id,
        input.note,
        store.clock.now_ms(),
    )?;
    let emitted = store.emit_batch(Some(&actor.user_id), batch)?;

    Ok(json!({
        "orderId": order.id,
        "saleId": sale_id,
        "folio": delivery_folio(&emitted),
        "totalCents": order.total_cents,
        "paidCents": order.total_cents,
    }))
}
