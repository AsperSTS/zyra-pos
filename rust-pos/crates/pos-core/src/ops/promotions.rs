//! Operaciones de negocio para promociones y precios de clientes (R71).

use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::{self, Actor, Permission};
use crate::dto::promotions::{CreatePromotionInput, EndPromotionInput, SetCustomerPriceInput};
use crate::error::{CoreError, Result};
use crate::events::payloads::{
    CustomerPriceSetPayload, PromoCreatedPayload, PromoDeletedPayload, PromoEndedPayload,
};
use crate::events::{EventKind, NewEvent};
use crate::money::Cents;
use crate::store::Store;

pub fn create_promotion(
    actor: &Actor,
    store: &mut Store,
    input: CreatePromotionInput,
) -> Result<Value> {
    auth::require(actor, Permission::CambiarPrecio, store.clock.now_ms())?;
    validate_create_promo_input(&input)?;

    let promo_id = format!("promo_{}", Uuid::now_v7());
    let mut rule = input.rule_payload.clone();
    if !input.product_ids.is_empty() {
        if let Some(obj) = rule.as_object_mut() {
            obj.insert("product_ids".to_string(), json!(input.product_ids));
        }
    }

    let payload = PromoCreatedPayload {
        promo_id: promo_id.clone(),
        name: input.name.trim().to_string(),
        kind: input.kind.trim().to_string(),
        rule_payload: rule,
        start_at: input.start_at,
        end_at: input.end_at,
    };

    let mut events = vec![NewEvent {
        kind: EventKind::PromoCreated.into(),
        payload: serde_json::to_value(&payload).map_err(|e| CoreError::msg(e.to_string()))?,
    }];

    // Si es precio especial de cliente, también emitir customer.price_set
    if input.kind == "customer_price" || input.kind == "precio_cliente" {
        if let Some(cid) = input
            .rule_payload
            .get("customer_id")
            .and_then(Value::as_str)
        {
            if let Some(sp) = input
                .rule_payload
                .get("special_price_cents")
                .and_then(Value::as_i64)
            {
                for pid in &input.product_ids {
                    events.push(NewEvent {
                        kind: EventKind::CustomerPriceSet.into(),
                        payload: serde_json::to_value(CustomerPriceSetPayload {
                            customer_id: cid.to_string(),
                            product_id: pid.clone(),
                            special_price_cents: Cents(sp),
                        })?,
                    });
                }
            }
        }
    }

    store.emit_batch(Some(&actor.user_id), events)?;
    Ok(json!({ "id": promo_id }))
}

/// Primer entero que exista bajo alguna de las claves (los eventos viejos usan otros nombres).
fn first_i64(rule: &Value, keys: &[&str]) -> Option<i64> {
    keys.iter()
        .find_map(|k| rule.get(*k))
        .and_then(Value::as_i64)
}

fn validate_n_por_m(rule: &Value) -> Result<()> {
    let buy = first_i64(rule, &["buy", "buy_qty"])
        .ok_or_else(|| CoreError::msg("Indique la cantidad a comprar (n en n por m)."))?;
    let pay = first_i64(rule, &["pay", "pay_qty"])
        .ok_or_else(|| CoreError::msg("Indique la cantidad a pagar (m en n por m)."))?;
    if buy <= pay || pay < 1 {
        return Err(CoreError::msg("En n por m, la cantidad a comprar debe ser mayor a la cantidad a pagar (ej. 2x1, 3x2)."));
    }
    Ok(())
}

fn validate_wholesale(rule: &Value) -> Result<()> {
    let min_qty = first_i64(rule, &["min_qty_milli", "min_qty"])
        .ok_or_else(|| CoreError::msg("Indique la cantidad mínima para precio de mayoreo."))?;
    let price = first_i64(rule, &["wholesale_price_cents", "unit_price_cents"])
        .ok_or_else(|| CoreError::msg("Indique el precio unitario de mayoreo."))?;
    if min_qty <= 0 || price <= 0 {
        return Err(CoreError::msg(
            "La cantidad mínima y el precio de mayoreo deben ser mayores a cero.",
        ));
    }
    Ok(())
}

fn validate_customer_price(rule: &Value) -> Result<()> {
    let cid = rule
        .get("customer_id")
        .and_then(Value::as_str)
        .unwrap_or("");
    let price = first_i64(rule, &["special_price_cents"]).unwrap_or(0);
    if cid.trim().is_empty() || price <= 0 {
        return Err(CoreError::msg(
            "Indique el cliente y un precio especial mayor a cero.",
        ));
    }
    Ok(())
}

fn validate_create_promo_input(input: &CreatePromotionInput) -> Result<()> {
    if input.name.trim().is_empty() {
        return Err(CoreError::msg("El nombre de la promoción es obligatorio."));
    }
    if let (Some(s), Some(e)) = (input.start_at, input.end_at) {
        if s >= e {
            return Err(CoreError::msg(
                "La fecha de inicio debe ser anterior a la de término.",
            ));
        }
    }

    match input.kind.as_str() {
        "n_por_m" => validate_n_por_m(&input.rule_payload),
        "wholesale" | "mayoreo" => validate_wholesale(&input.rule_payload),
        "customer_price" | "precio_cliente" => validate_customer_price(&input.rule_payload),
        _ => Err(CoreError::msg("Tipo de promoción no reconocido.")),
    }
}

pub fn end_promotion(actor: &Actor, store: &mut Store, input: EndPromotionInput) -> Result<Value> {
    auth::require(actor, Permission::CambiarPrecio, store.clock.now_ms())?;

    let exists: bool = store
        .conn
        .query_row(
            "SELECT 1 FROM promotions WHERE id = ?1",
            params![input.promo_id],
            |_| Ok(true),
        )
        .optional()?
        .unwrap_or(false);
    if !exists {
        return Err(CoreError::msg("La promoción no existe."));
    }

    let already_ended: bool = store
        .conn
        .query_row(
            "SELECT 1 FROM promotion_ends WHERE promo_id = ?1",
            params![input.promo_id],
            |_| Ok(true),
        )
        .optional()?
        .unwrap_or(false);
    if already_ended {
        return Err(CoreError::msg(
            "La promoción ya ha sido finalizada previamente.",
        ));
    }

    let payload = PromoEndedPayload {
        promo_id: input.promo_id.clone(),
        ended_at: store.clock.now_ms(),
        reason: input.reason,
    };

    let event = NewEvent {
        kind: EventKind::PromoEnded.into(),
        payload: serde_json::to_value(&payload).map_err(|e| CoreError::msg(e.to_string()))?,
    };

    store.emit_batch(Some(&actor.user_id), vec![event])?;
    Ok(json!({ "id": input.promo_id }))
}

pub fn delete_promotion(actor: &Actor, store: &mut Store, promo_id: String) -> Result<Value> {
    auth::require(actor, Permission::CambiarPrecio, store.clock.now_ms())?;

    let exists: bool = store
        .conn
        .query_row(
            "SELECT 1 FROM promotions WHERE id = ?1",
            params![promo_id],
            |_| Ok(true),
        )
        .optional()?
        .unwrap_or(false);
    if !exists {
        return Err(CoreError::msg("La promoción no existe."));
    }

    let payload = PromoDeletedPayload {
        promo_id: promo_id.clone(),
        deleted_at: store.clock.now_ms(),
    };
    let event = NewEvent {
        kind: EventKind::PromoDeleted.into(),
        payload: serde_json::to_value(&payload).map_err(|e| CoreError::msg(e.to_string()))?,
    };

    store.emit_batch(Some(&actor.user_id), vec![event])?;
    Ok(json!({ "id": promo_id }))
}

pub fn set_customer_price(
    actor: &Actor,
    store: &mut Store,
    input: SetCustomerPriceInput,
) -> Result<Value> {
    auth::require(actor, Permission::CambiarPrecio, store.clock.now_ms())?;

    if input.special_price_cents <= 0 {
        return Err(CoreError::msg("El precio especial debe ser mayor a cero."));
    }

    let customer_exists: bool = store
        .conn
        .query_row(
            "SELECT 1 FROM customers WHERE id = ?1",
            params![input.customer_id],
            |_| Ok(true),
        )
        .optional()?
        .unwrap_or(false);
    if !customer_exists {
        return Err(CoreError::msg("El cliente especificado no existe."));
    }

    let product_exists: bool = store
        .conn
        .query_row(
            "SELECT 1 FROM products WHERE id = ?1",
            params![input.product_id],
            |_| Ok(true),
        )
        .optional()?
        .unwrap_or(false);
    if !product_exists {
        return Err(CoreError::msg("El producto especificado no existe."));
    }

    let payload = CustomerPriceSetPayload {
        customer_id: input.customer_id.clone(),
        product_id: input.product_id.clone(),
        special_price_cents: Cents(input.special_price_cents),
    };

    let event = NewEvent {
        kind: EventKind::CustomerPriceSet.into(),
        payload: serde_json::to_value(&payload).map_err(|e| CoreError::msg(e.to_string()))?,
    };

    store.emit_batch(Some(&actor.user_id), vec![event])?;
    Ok(json!({ "success": true }))
}
