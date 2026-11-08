//! Operaciones de negocio para pedidos y apartados (R68–R70).
//!
//! - R68: Apartado reserva inventario en disponible; liquidación crea venta; cancelación devuelve anticipo por omisión (D11).
//! - R69: Encargo para artículos que pueden no existir en catálogo; líneas de texto libre, precio, fecha de entrega.
//! - R70: Anticipos en efectivo entran a la caja del turno automáticamente.

use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::{self, Actor, Permission};
use crate::dto::{
    AddDepositInput, CancelOrderInput, CreateOrderInput, DeliverOrderInput, OrderDetail,
    OrderItemInput,
};
use crate::error::{CoreError, Result};
use crate::events::payloads::{
    CashMovedPayload, CreditOpenedPayload, CreditPaymentPayload, OrderCancelledPayload,
    OrderCreatedPayload, OrderDeliveredPayload, OrderDepositAddedPayload, OrderItemPayload,
    OrderReadyPayload, SaleCompletedPayload, SaleItemPayload, SalePaymentPayload,
};
use crate::events::{EventKind, NewEvent};
use crate::money::{line_total, Cents, Milli};
use crate::ops::cash::{open_session, CASH_MOVE_IN, CASH_MOVE_OUT};
use crate::queries::{get_available_stock, get_order};
use crate::store::Store;

fn check_device(store: &Store) -> Result<()> {
    let is_revoked: bool = store
        .conn
        .query_row(
            "SELECT 1 FROM device_revocations WHERE device_id = ?1",
            params![store.device_id],
            |_| Ok(true),
        )
        .unwrap_or(false);
    if is_revoked {
        return Err(CoreError::msg(
            "Este equipo fue dado de baja y no puede operar.",
        ));
    }
    Ok(())
}

fn validate_customer(store: &Store, customer_id: &str) -> Result<()> {
    let exists: bool = store
        .conn
        .query_row(
            "SELECT 1 FROM customers WHERE id = ?1",
            params![customer_id],
            |_| Ok(true),
        )
        .unwrap_or(false);
    if !exists {
        return Err(CoreError::msg("El cliente especificado no existe."));
    }
    Ok(())
}

fn build_order_items(
    store: &Store,
    kind: &str,
    items: &[OrderItemInput],
) -> Result<(Vec<OrderItemPayload>, i64)> {
    if items.is_empty() {
        return Err(CoreError::msg(
            "El pedido debe contener al menos un artículo.",
        ));
    }
    let mut out = Vec::new();
    let mut total_cents = 0i64;
    for (idx, item) in items.iter().enumerate() {
        if item.qty_milli <= 0 {
            return Err(CoreError::msg("La cantidad debe ser mayor que cero."));
        }
        if item.unit_price_cents <= 0 {
            return Err(CoreError::msg("El precio debe ser mayor que cero."));
        }
        if let Some(ref pid) = item.product_id {
            let active: Option<i64> = store
                .conn
                .query_row(
                    "SELECT active FROM products WHERE id = ?1",
                    params![pid],
                    |r| r.get(0),
                )
                .optional()?;
            // R12: Rechazar productos inactivos
            if active == Some(0) {
                return Err(CoreError::msg(format!(
                    "El producto '{}' está inactivo y no se puede vender ni apartar.",
                    item.name
                )));
            }
        }
        if kind == "layaway" {
            let pid = item.product_id.as_deref().ok_or_else(|| {
                CoreError::msg("Los apartados requieren seleccionar un producto del catálogo.")
            })?;
            let disp = get_available_stock(&store.conn, pid)?;
            if item.qty_milli > disp {
                return Err(CoreError::msg(format!(
                    "No hay suficiente existencia disponible de '{}' (disponible: {}, solicitado: {}).",
                    item.name,
                    disp / 1000,
                    item.qty_milli / 1000
                )));
            }
        }
        let line = line_total(Milli(item.qty_milli), Cents(item.unit_price_cents))?;
        total_cents += line.0;
        out.push(OrderItemPayload {
            item_id: format!("item_{idx}_{}", Uuid::now_v7()),
            product_id: item.product_id.clone(),
            name: item.name.clone(),
            qty: Milli(item.qty_milli),
            unit_price: Cents(item.unit_price_cents),
            subtotal: line,
        });
    }
    Ok((out, total_cents))
}

pub fn create_order(
    actor: &Actor,
    store: &mut Store,
    input: CreateOrderInput,
) -> Result<OrderDetail> {
    auth::require(actor, Permission::Vender, store.clock.now_ms())?;
    check_device(store)?;
    validate_customer(store, &input.customer_id)?;

    let kind = input.kind.to_lowercase();
    if kind != "layaway" && kind != "special_order" {
        return Err(CoreError::msg(
            "Tipo de pedido no válido. Use 'layaway' o 'special_order'.",
        ));
    }

    let (items, total_cents) = build_order_items(store, &kind, &input.items)?;
    let dep = input.deposit_cents;
    if dep < 0 || dep > total_cents {
        return Err(CoreError::msg(
            "El anticipo no puede ser negativo ni mayor al total.",
        ));
    }

    let method = input.deposit_method.unwrap_or_else(|| "efectivo".into());
    let mut batch = Vec::new();
    let order_id = Uuid::now_v7().to_string();

    let created_payload = OrderCreatedPayload {
        order_id: order_id.clone(),
        kind,
        customer_id: input.customer_id,
        total_cents: Cents(total_cents),
        deposit_cents: Cents(dep),
        due_date: input.due_date,
        items,
        note: input.note,
    };
    batch.push(NewEvent {
        kind: EventKind::OrderCreated.into(),
        payload: serde_json::to_value(&created_payload)?,
    });

    if dep > 0 && method == "efectivo" {
        if let Some((sess_id, _, _)) = open_session(store)? {
            batch.push(NewEvent {
                kind: EventKind::CashMoved.into(),
                payload: serde_json::to_value(CashMovedPayload {
                    move_id: format!("cm_{}", Uuid::now_v7()),
                    session_id: sess_id,
                    kind: CASH_MOVE_IN.to_string(),
                    amount_cents: Cents(dep),
                    reason: format!("Anticipo pedido {}", order_id),
                    authorized_by: None,
                })?,
            });
        }
    }

    store.emit_batch(Some(&actor.user_id), batch)?;
    get_order(&store.conn, &order_id)?
        .ok_or_else(|| CoreError::msg("No se pudo cargar el pedido creado."))
}

pub fn add_deposit(actor: &Actor, store: &mut Store, input: AddDepositInput) -> Result<()> {
    auth::require(actor, Permission::Vender, store.clock.now_ms())?;
    check_device(store)?;

    let order = get_order(&store.conn, &input.order_id)?
        .ok_or_else(|| CoreError::msg("El pedido especificado no existe."))?;

    if order.status != "pending" && order.status != "ready" {
        return Err(CoreError::msg(format!(
            "No se puede agregar anticipo a un pedido en estado '{}'.",
            order.status
        )));
    }
    if input.amount_cents <= 0 {
        return Err(CoreError::msg("El anticipo debe ser mayor que cero."));
    }
    if input.amount_cents > order.balance_cents {
        return Err(CoreError::msg(
            "El anticipo no puede superar el saldo pendiente.",
        ));
    }

    let mut batch = Vec::new();
    let dep_id = Uuid::now_v7().to_string();

    batch.push(NewEvent {
        kind: EventKind::OrderDepositAdded.into(),
        payload: serde_json::to_value(&OrderDepositAddedPayload {
            order_id: input.order_id.clone(),
            deposit_id: dep_id,
            amount_cents: Cents(input.amount_cents),
            method: input.method.clone(),
            note: input.note,
        })?,
    });

    if input.method == "efectivo" {
        if let Some((sess_id, _, _)) = open_session(store)? {
            batch.push(NewEvent {
                kind: EventKind::CashMoved.into(),
                payload: serde_json::to_value(CashMovedPayload {
                    move_id: format!("cm_{}", Uuid::now_v7()),
                    session_id: sess_id,
                    kind: CASH_MOVE_IN.to_string(),
                    amount_cents: Cents(input.amount_cents),
                    reason: format!("Anticipo pedido {}", input.order_id),
                    authorized_by: None,
                })?,
            });
        }
    }

    store.emit_batch(Some(&actor.user_id), batch)?;
    Ok(())
}

pub fn mark_ready(
    actor: &Actor,
    store: &mut Store,
    order_id: &str,
    note: Option<String>,
) -> Result<()> {
    auth::require(actor, Permission::Vender, store.clock.now_ms())?;
    check_device(store)?;

    let order = get_order(&store.conn, order_id)?
        .ok_or_else(|| CoreError::msg("El pedido especificado no existe."))?;

    if order.status != "pending" {
        return Err(CoreError::msg(
            "Solo se pueden marcar como listos los pedidos pendientes.",
        ));
    }

    let batch = vec![NewEvent {
        kind: EventKind::OrderReady.into(),
        payload: serde_json::to_value(&OrderReadyPayload {
            order_id: order_id.to_string(),
            ready_at: store.clock.now_ms(),
            note,
        })?,
    }];

    store.emit_batch(Some(&actor.user_id), batch)?;
    Ok(())
}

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

pub fn deliver_order(actor: &Actor, store: &mut Store, input: DeliverOrderInput) -> Result<Value> {
    auth::require(actor, Permission::Vender, store.clock.now_ms())?;
    check_device(store)?;

    let order = get_order(&store.conn, &input.order_id)?
        .ok_or_else(|| CoreError::msg("El pedido especificado no existe."))?;

    if order.status != "pending" && order.status != "ready" {
        return Err(CoreError::msg(format!(
            "No se puede entregar un pedido en estado '{}'.",
            order.status
        )));
    }

    let rem = order.balance_cents;
    let (sale_payments, cash_paid) = build_delivery_payments(&order, rem, &input)?;
    let sale_id = Uuid::now_v7().to_string();
    // B13, R26: Folio vacío para que store.rs::fill_sale_numbering asigne el consecutivo de 5 dígitos
    let folio = String::new();
    let session = open_session(store)?;

    let sale_items = build_delivery_sale_items(store, &order);
    let sale_payload = SaleCompletedPayload {
        sale: json!({
            "id": sale_id,
            "folio": folio,
            "sale_number": 0,
            "device_id": store.device_id,
            "cash_session_id": session.as_ref().map(|(s, _, _)| s.clone()),
            "customer_id": order.customer_id,
            "order_id": order.id,
            "subtotal_cents": order.total_cents,
            "discount_cents": 0,
            "total_cents": order.total_cents,
            "paid_cents": cash_paid,
            "change_cents": 0,
            "payment_method": "efectivo",
            "note": input.note,
            "status": "cerrada",
        }),
        items: sale_items
            .iter()
            .map(serde_json::to_value)
            .collect::<std::result::Result<Vec<_>, _>>()?,
        payments: sale_payments
            .iter()
            .map(serde_json::to_value)
            .collect::<std::result::Result<Vec<_>, _>>()?,
    };

    let session_id_ref = session.as_ref().map(|(s, _, _)| s.as_str());
    let batch = build_delivery_events(
        &order,
        &sale_id,
        &sale_payload,
        cash_paid,
        session_id_ref,
        input.note,
        store.clock.now_ms(),
    )?;

    let emitted = store.emit_batch(Some(&actor.user_id), batch)?;

    let final_folio = emitted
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
        .to_string();

    Ok(json!({
        "orderId": order.id,
        "saleId": sale_id,
        "folio": final_folio,
        "totalCents": order.total_cents,
        "paidCents": order.total_cents,
    }))
}

fn build_cancel_events(
    order: &OrderDetail,
    refund_cash: bool,
    reason: String,
    session_id: Option<&str>,
    now: i64,
) -> Result<Vec<NewEvent>> {
    let dep = order.deposit_cents;
    let mut batch = Vec::new();

    if refund_cash {
        batch.push(NewEvent {
            kind: EventKind::OrderCancelled.into(),
            payload: serde_json::to_value(&OrderCancelledPayload {
                order_id: order.id.clone(),
                cancelled_at: now,
                reason,
                refund_amount_cents: Cents(dep),
            })?,
        });
        if dep > 0 {
            if let Some(sid) = session_id {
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
        }
    } else {
        batch.push(NewEvent {
            kind: EventKind::OrderCancelled.into(),
            payload: serde_json::to_value(&OrderCancelledPayload {
                order_id: order.id.clone(),
                cancelled_at: now,
                reason: format!("{} (saldo a favor)", reason),
                refund_amount_cents: Cents(0),
            })?,
        });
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
    }
    Ok(batch)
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
