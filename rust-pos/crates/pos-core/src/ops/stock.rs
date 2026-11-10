//! Reglas de inventario, entradas de mercancía, mermas, ajustes y estrategias de precio (R13–R17).

use rusqlite::params;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::{self, Actor, Permission};
use crate::error::{Error as CoreError, Result};
use crate::events::payloads::{
    PriceChangedPayload, PriceScheduleCancelledPayload, PriceScheduledPayload, StockCountedPayload,
    StockLossPayload, StockReceivedPayload,
};
use crate::events::EventKind;
use crate::money::{Cents, Milli};
use crate::queries::stock::{get_current_stock, get_price_info};
use crate::store::Store;
use crate::NewEvent;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ReceiveStockInput {
    pub product_id: String,
    pub qty_milli: i64,
    pub unit_cost_cents: Option<i64>,
    pub price_strategy: Option<String>,
    pub new_price_cents: Option<i64>,
    pub supplier: Option<String>,
    pub reference: Option<String>,
    pub note: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct LossStockInput {
    pub product_id: String,
    pub qty_milli: i64,
    pub reason: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AdjustStockInput {
    pub product_id: String,
    pub counted_milli: i64,
    pub note: Option<String>,
    pub reason: Option<String>,
}

fn check_product_exists(store: &Store, product_id: &str) -> Result<String> {
    let name: String = store
        .conn
        .query_row(
            "SELECT name FROM products WHERE id = ?1",
            params![product_id],
            |r| r.get(0),
        )
        .map_err(|_| CoreError::msg("El producto ya no existe."))?;
    Ok(name)
}

/// Revisa permisos y datos de una entrada de mercancía; devuelve la estrategia de precio (R17).
fn validate_receive(actor: &Actor, store: &Store, input: &ReceiveStockInput) -> Result<String> {
    auth::require(actor, Permission::EntradaStock, store.clock.now_ms())?;
    check_product_exists(store, &input.product_id)?;

    if input.qty_milli <= 0 {
        return Err(CoreError::msg(
            "Una compra o devolución no puede tener cantidad negativa o cero.",
        ));
    }
    if input.unit_cost_cents.is_some_and(|cost| cost < 0) {
        return Err(CoreError::msg("El costo debe ser mayor o igual a cero."));
    }

    let strategy = input
        .price_strategy
        .as_deref()
        .unwrap_or("KEEP")
        .to_uppercase();
    if strategy != "KEEP" {
        auth::require(actor, Permission::CambiarPrecio, store.clock.now_ms())?;
        if !matches!(input.new_price_cents, Some(p) if p > 0) {
            return Err(CoreError::msg("Falta el precio de venta nuevo."));
        }
    }
    Ok(strategy)
}

/// R13: evento de precio que acompaña la entrada: cambio inmediato (ALL), programado para cuando
/// baje el stock actual (NEW_ONLY) o ninguno (KEEP).
fn price_event(
    strategy: &str,
    product_id: &str,
    new_price_cents: Option<i64>,
    note: &Option<String>,
    current_price: i64,
    stock_before: i64,
) -> Result<Option<NewEvent>> {
    let new_price = new_price_cents.unwrap_or(current_price);
    let reason = Some(note.clone().unwrap_or_default());
    Ok(match strategy {
        "ALL" => Some(NewEvent::new(
            EventKind::PriceChanged.as_str(),
            serde_json::to_value(PriceChangedPayload {
                product_id: product_id.to_string(),
                price_cents: Cents(new_price),
                old_price_cents: Cents(current_price),
                strategy: "ALL".into(),
                reason,
            })?,
        )),
        "NEW_ONLY" => Some(NewEvent::new(
            EventKind::PriceScheduled.as_str(),
            serde_json::to_value(PriceScheduledPayload {
                schedule_id: format!("ps_{}", uuid::Uuid::now_v7()),
                product_id: product_id.to_string(),
                scheduled_price_cents: Cents(new_price),
                effective_at: stock_before,
                threshold_stock_milli: Milli(stock_before),
                apply_mode: "NEW_ONLY".into(),
                reason,
            })?,
        )),
        _ => None,
    })
}

// R13, R14, R17
pub fn receive_stock(actor: &Actor, store: &mut Store, input: ReceiveStockInput) -> Result<Value> {
    let strategy = validate_receive(actor, store, &input)?;

    let price_info = get_price_info(&store.conn, &input.product_id)?;
    let current_price = price_info["current_price_cents"].as_i64().unwrap_or(0);
    let stock_before = get_current_stock(&store.conn, &input.product_id)?;
    let stock_after = stock_before + input.qty_milli;

    let mut batch = vec![NewEvent::new(
        EventKind::StockReceived.as_str(),
        serde_json::to_value(StockReceivedPayload {
            move_id: Some(format!("sm_{}", uuid::Uuid::now_v7())),
            product_id: input.product_id.clone(),
            qty_milli: Milli(input.qty_milli),
            unit_cost_cents: input.unit_cost_cents.map(Cents),
            supplier: input.supplier,
            reference: input.reference,
            note: input.note.clone(),
            reason: input.reason.unwrap_or_else(|| "compra".into()),
        })?,
    )];
    batch.extend(price_event(
        &strategy,
        &input.product_id,
        input.new_price_cents,
        &input.note,
        current_price,
        stock_before,
    )?);

    store.emit_batch(Some(&actor.user_id), batch)?;

    Ok(json!({
        "product_id": input.product_id,
        "stock_before_milli": stock_before,
        "stock_after_milli": stock_after,
        "qty_milli": input.qty_milli,
    }))
}

// R16
pub fn loss_stock(actor: &Actor, store: &mut Store, input: LossStockInput) -> Result<Value> {
    auth::require(actor, Permission::EntradaStock, store.clock.now_ms())?;
    check_product_exists(store, &input.product_id)?;

    if input.qty_milli <= 0 {
        return Err(CoreError::msg(
            "La cantidad de merma debe ser mayor a cero.",
        ));
    }

    let current_stock = get_current_stock(&store.conn, &input.product_id)?;
    if current_stock < input.qty_milli {
        return Err(CoreError::msg(format!(
            "No se puede dejar stock negativo: sólo hay {} en inventario.",
            current_stock / 1000
        )));
    }

    let reason = input.reason.as_deref().unwrap_or("caducado");
    let allowed_reasons = ["caducado", "roto", "robo", "muestra", "otro"];
    if !allowed_reasons.contains(&reason) {
        return Err(CoreError::msg(
            "El motivo no corresponde a este tipo de movimiento.",
        ));
    }

    let ev = NewEvent::new(
        EventKind::StockLoss.as_str(),
        serde_json::to_value(StockLossPayload {
            move_id: format!("sm_{}", uuid::Uuid::now_v7()),
            product_id: input.product_id.clone(),
            qty_milli: Milli(input.qty_milli),
            reason: reason.to_string(),
            note: input.note,
        })?,
    );
    store.emit_batch(Some(&actor.user_id), vec![ev])?;

    Ok(json!({
        "product_id": input.product_id,
        "stock_before_milli": current_stock,
        "stock_after_milli": current_stock - input.qty_milli,
    }))
}

// R14, R16
pub fn adjust_stock(actor: &Actor, store: &mut Store, input: AdjustStockInput) -> Result<Value> {
    auth::require(actor, Permission::EntradaStock, store.clock.now_ms())?;
    check_product_exists(store, &input.product_id)?;

    if input.counted_milli < 0 {
        return Err(CoreError::msg("El conteo físico no puede ser negativo."));
    }

    let current_stock = get_current_stock(&store.conn, &input.product_id)?;
    if input.counted_milli == current_stock {
        return Err(CoreError::msg(
            "El conteo coincide con el sistema: no hay nada que ajustar.",
        ));
    }

    let ev = NewEvent::new(
        EventKind::StockCounted.as_str(),
        serde_json::to_value(StockCountedPayload {
            move_id: format!("sm_{}", uuid::Uuid::now_v7()),
            product_id: input.product_id.clone(),
            counted_milli: Milli(input.counted_milli),
            previous_milli: Milli(current_stock),
            reason: input.reason.unwrap_or_else(|| "conteo_fisico".into()),
            note: input
                .note
                .unwrap_or_else(|| format!("Conteo físico: {}", input.counted_milli / 1000)),
        })?,
    );
    store.emit_batch(Some(&actor.user_id), vec![ev])?;

    Ok(json!({
        "product_id": input.product_id,
        "stock_before_milli": current_stock,
        "stock_after_milli": input.counted_milli,
        "delta_milli": input.counted_milli - current_stock,
    }))
}

// R17
pub fn change_price(
    actor: &Actor,
    store: &mut Store,
    product_id: &str,
    new_price_cents: i64,
    strategy: &str,
    reason: &str,
) -> Result<Value> {
    auth::require(actor, Permission::CambiarPrecio, store.clock.now_ms())?;
    check_product_exists(store, product_id)?;

    if new_price_cents <= 0 {
        return Err(CoreError::msg("El nuevo precio debe ser mayor a cero."));
    }

    let price_info = get_price_info(&store.conn, product_id)?;
    let old_price = price_info["current_price_cents"].as_i64().unwrap_or(0);

    let ev = NewEvent::new(
        EventKind::PriceChanged.as_str(),
        serde_json::to_value(PriceChangedPayload {
            product_id: product_id.to_string(),
            price_cents: Cents(new_price_cents),
            old_price_cents: Cents(old_price),
            strategy: strategy.to_string(),
            reason: Some(reason.to_string()),
        })?,
    );
    store.emit_batch(Some(&actor.user_id), vec![ev])?;

    Ok(json!({
        "product_id": product_id,
        "old_price_cents": old_price,
        "new_price_cents": new_price_cents,
    }))
}

// R13
pub fn cancel_pending_price(actor: &Actor, store: &mut Store, product_id: &str) -> Result<Value> {
    auth::require(actor, Permission::CambiarPrecio, store.clock.now_ms())?;
    check_product_exists(store, product_id)?;

    let ev = NewEvent::new(
        EventKind::PriceScheduleCancelled.as_str(),
        serde_json::to_value(PriceScheduleCancelledPayload {
            product_id: product_id.to_string(),
            schedule_id: None,
            reason: Some("cancelado por usuario".into()),
        })?,
    );
    store.emit_batch(Some(&actor.user_id), vec![ev])?;

    Ok(json!({"ok": true}))
}
