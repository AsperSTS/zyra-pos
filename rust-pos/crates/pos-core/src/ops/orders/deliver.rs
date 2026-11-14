//! Entrega y cobro del saldo de un pedido (R68–R70).

use rusqlite::{params, OptionalExtension};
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

/// Código, unidad y costo vigentes del producto de un renglón; los de texto libre van como pieza.
fn product_snapshot(
    store: &Store,
    product_id: Option<&str>,
) -> Result<(String, String, Option<i64>)> {
    let Some(pid) = product_id else {
        return Ok((String::new(), "PZA".into(), None));
    };
    let found = store
        .conn
        .query_row(
            "SELECT barcode, unit, cost_cents FROM products WHERE id = ?1",
            params![pid],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    Ok(found.unwrap_or_else(|| (String::new(), "PZA".into(), None)))
}

/// Renglones de la venta: congelan código, unidad y costo del momento de la entrega (R19).
fn build_delivery_sale_items(store: &Store, order: &OrderDetail) -> Result<Vec<SaleItemPayload>> {
    order
        .items
        .iter()
        .map(|item| {
            let (code, unit, cost) = product_snapshot(store, item.product_id.as_deref())?;
            Ok(SaleItemPayload {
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
            })
        })
        .collect()
}

/// Lo que el cliente entrega hoy para liquidar el saldo.
struct BalancePayments {
    parts: Vec<SalePaymentPayload>,
    /// Efectivo que se queda en la caja (ya sin el cambio).
    cash_in: i64,
    change: i64,
    /// Todo lo recibido hoy, con el cambio incluido.
    received: i64,
}

/// Formas de pago pedidas para el saldo; sin lista, una sola con la forma de pago de la entrega.
fn requested_parts(input: &DeliverOrderInput, balance: i64) -> Vec<SalePaymentPayload> {
    match &input.payments {
        Some(parts) if !parts.is_empty() => parts
            .iter()
            .map(|p| SalePaymentPayload {
                method: p.method.clone(),
                amount: Cents(p.amount_cents),
                reference: p.reference.clone(),
            })
            .collect(),
        _ => vec![SalePaymentPayload {
            method: input.payment_method.clone(),
            amount: Cents(balance),
            reference: None,
        }],
    }
}

/// R23 aplicado al saldo del pedido: cada pago es mayor que cero y en efectivo, tarjeta o
/// transferencia; lo que no es efectivo no pasa del saldo, el efectivo cubre el resto y solo
/// el efectivo da cambio. Un pedido no se liquida a fiado: no abriría ningún crédito.
fn balance_payments(input: &DeliverOrderInput, balance: i64) -> Result<BalancePayments> {
    let mut out = BalancePayments {
        parts: Vec::new(),
        cash_in: 0,
        change: 0,
        received: 0,
    };
    if balance <= 0 {
        return Ok(out);
    }
    let (mut cash, mut non_cash) = (0i64, 0i64);
    out.parts = requested_parts(input, balance);
    for p in &out.parts {
        if p.amount.0 <= 0 {
            return Err(CoreError::msg(
                "El monto de cada pago debe ser mayor que cero.",
            ));
        }
        match p.method.as_str() {
            "efectivo" => cash += p.amount.0,
            "tarjeta" | "transferencia" => non_cash += p.amount.0,
            _ => {
                return Err(CoreError::msg(
                    "El saldo de un pedido se paga en efectivo, tarjeta o transferencia.",
                ))
            }
        }
    }
    if non_cash > balance {
        return Err(CoreError::msg(
            "Los pagos que no son en efectivo no pueden superar el saldo.",
        ));
    }
    let needed_cash = balance - non_cash;
    if cash < needed_cash {
        return Err(CoreError::msg(
            "El pago proporcionado no cubre el saldo pendiente.",
        ));
    }
    out.cash_in = needed_cash;
    out.change = cash - needed_cash;
    out.received = cash + non_cash;
    Ok(out)
}

/// Pagos de la venta que nace de la entrega: el anticipo ya recibido y lo de hoy.
fn delivery_payments(order: &OrderDetail, today: &BalancePayments) -> Vec<SalePaymentPayload> {
    let mut payments = Vec::new();
    if order.deposit_cents > 0 {
        payments.push(SalePaymentPayload {
            method: "anticipo".into(),
            amount: Cents(order.deposit_cents),
            reference: Some(format!("Anticipo pedido {}", order.id)),
        });
    }
    payments.extend(today.parts.iter().cloned());
    payments
}

/// Forma de pago que resume la venta: la única usada o `mixto`.
fn summary_method(payments: &[SalePaymentPayload]) -> String {
    let mut methods = payments.iter().map(|p| p.method.as_str());
    match methods.next() {
        None => "efectivo".to_string(),
        Some(first) if methods.all(|m| m == first) => first.to_string(),
        Some(_) => crate::ops::sales::PAYMENT_MIXED.to_string(),
    }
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

/// La venta que nace de la entrega: el total del pedido, pagado con el anticipo y lo de hoy.
fn delivery_sale_payload(
    store: &Store,
    order: &OrderDetail,
    sale_id: &str,
    session_id: Option<&str>,
    today: &BalancePayments,
    note: &Option<String>,
) -> Result<SaleCompletedPayload> {
    let items = build_delivery_sale_items(store, order)?;
    let payments = delivery_payments(order, today);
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
            // R23: lo pagado menos el cambio es exactamente el total.
            "paid_cents": order.deposit_cents + today.received,
            "change_cents": today.change,
            "payment_method": summary_method(&payments),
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
    let today = balance_payments(&input, order.balance_cents)?;
    let sale_id = Uuid::now_v7().to_string();
    let session = open_session(store)?;
    let session_id = session.as_ref().map(|(s, _, _)| s.as_str());

    let sale_payload =
        delivery_sale_payload(store, &order, &sale_id, session_id, &today, &input.note)?;
    let batch = build_delivery_events(
        &order,
        &sale_id,
        &sale_payload,
        today.cash_in,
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
        "changeCents": today.change,
    }))
}
