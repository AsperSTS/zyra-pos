//! Operaciones de negocio para pedidos y apartados (R68–R70).
//!
//! - R68: Apartado reserva inventario en disponible; liquidación crea venta; cancelación devuelve anticipo por omisión (D11).
//! - R69: Encargo para artículos que pueden no existir en catálogo; líneas de texto libre, precio, fecha de entrega.
//! - R70: Anticipos en efectivo entran a la caja del turno automáticamente.

use rusqlite::{params, OptionalExtension};
use uuid::Uuid;

use crate::auth::{self, Actor, Permission};
use crate::dto::{AddDepositInput, CreateOrderInput, OrderDetail, OrderItemInput};
use crate::error::{CoreError, Result};
use crate::events::payloads::{
    CashMovedPayload, OrderCreatedPayload, OrderDepositAddedPayload, OrderItemPayload,
    OrderReadyPayload,
};
use crate::events::{EventKind, NewEvent};
use crate::money::{line_total, Cents, Milli};
use crate::ops::cash::{open_session, CASH_MOVE_IN};
use crate::queries::{get_available_stock, get_order};
use crate::store::Store;

pub(super) fn check_device(store: &Store) -> Result<()> {
    let is_revoked: bool = store
        .conn
        .query_row(
            "SELECT 1 FROM device_revocations WHERE device_id = ?1",
            params![store.device_id],
            |_| Ok(true),
        )
        .optional()?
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
        .optional()?
        .unwrap_or(false);
    if !exists {
        return Err(CoreError::msg("El cliente especificado no existe."));
    }
    Ok(())
}

/// Reglas de cada renglón: cantidad y precio positivos, producto activo (R12) y, en apartados,
/// existencia disponible suficiente.
fn validate_order_item(store: &Store, kind: &str, item: &OrderItemInput) -> Result<()> {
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
    Ok(())
}

/// Entrada de caja por el anticipo en efectivo; solo si hay caja abierta.
fn deposit_cash_event(
    store: &Store,
    order_id: &str,
    deposit_cents: i64,
    method: &str,
) -> Result<Option<NewEvent>> {
    if deposit_cents <= 0 || method != "efectivo" {
        return Ok(None);
    }
    let Some((sess_id, _, _)) = open_session(store)? else {
        return Ok(None);
    };
    Ok(Some(NewEvent {
        kind: EventKind::CashMoved.into(),
        payload: serde_json::to_value(CashMovedPayload {
            move_id: format!("cm_{}", Uuid::now_v7()),
            session_id: sess_id,
            kind: CASH_MOVE_IN.to_string(),
            amount_cents: Cents(deposit_cents),
            reason: format!("Anticipo pedido {}", order_id),
            authorized_by: None,
        })?,
    }))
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
        validate_order_item(store, kind, item)?;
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

    batch.extend(deposit_cash_event(store, &order_id, dep, &method)?);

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

mod cancel;
mod deliver;

pub use cancel::cancel_order;
pub use deliver::deliver_order;
