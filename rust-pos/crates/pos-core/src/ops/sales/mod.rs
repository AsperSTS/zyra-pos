//! Operaciones de venta, pagos mixtos y cancelación (R18–R30).

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::{self, Actor, Permission};
use crate::error::{CoreError, Result};
use crate::store::Store;

pub use super::cart::*;

pub const PAYMENT_CASH: &str = "efectivo";
pub const PAYMENT_CARD: &str = "tarjeta";
pub const PAYMENT_TRANSFER: &str = "transferencia";
pub const PAYMENT_CREDIT: &str = "fiado";
pub const PAYMENT_DEPOSIT: &str = "anticipo";
/// Resumen de una venta con más de una forma de pago; nunca es un pago en sí.
pub const PAYMENT_MIXED: &str = "mixto";

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PaymentPartInput {
    pub method: String,
    pub amount_cents: i64,
    pub reference: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SaleItemInput {
    pub product_id: Option<String>,
    pub code: Option<String>,
    pub name: Option<String>,
    pub qty_milli: i64,
    pub unit_price_cents: i64,
    pub discount_cents: Option<i64>,
    #[serde(default)]
    pub price_override_reason: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SaleInput {
    pub items: Vec<SaleItemInput>,
    pub payment_method: String,
    #[serde(default)]
    pub paid_cents: i64,
    pub payments: Option<Vec<PaymentPartInput>>,
    pub customer_id: Option<String>,
    #[serde(default)]
    pub discount_cents: i64,
    #[serde(default)]
    pub note: String,
}

// R18–R28
pub fn create_sale(actor: &Actor, store: &mut Store, input: SaleInput) -> Result<Value> {
    auth::require(actor, Permission::Vender, store.clock.now_ms())?;
    check_device_not_revoked(store)?;

    if input.items.is_empty() {
        return Err(CoreError::msg("El carrito está vacío. Agregue artículos."));
    }

    let cash_session_id = check_open_register_requirement(store)?;
    let (items_payload, gross_sum, line_disc_sum) =
        prepare_sale_items(actor, store, &input.items, input.customer_id.as_deref())?;

    let subtotal_after_lines = gross_sum - line_disc_sum;
    let cart_disc = input.discount_cents;
    let total = total_after_cart_discount(subtotal_after_lines, cart_disc)?;

    let items_with_cart_disc = apply_cart_discount(items_payload, cart_disc, subtotal_after_lines)?;
    let (raw_payments, cash_sum, non_cash_sum, fiado_amount) = parse_payments(&input, total)?;

    let needed_cash = total - non_cash_sum;
    let change = cash_sum - needed_cash;
    let total_paid = cash_sum + non_cash_sum;

    let now = store.clock.now_ms();
    let sale_id = Uuid::now_v7().to_string();
    // B13, R26: Folio vacío para que store.rs::fill_sale_numbering asigne el consecutivo de 5 dígitos
    let folio = String::new();

    let batch = build_sale_batch(
        &sale_id,
        &folio,
        store.device_id.clone(),
        cash_session_id,
        now,
        gross_sum,
        line_disc_sum,
        cart_disc,
        total,
        total_paid,
        change,
        &input,
        items_with_cart_disc,
        raw_payments,
        fiado_amount,
    )?;
    let emitted = store.emit_batch(Some(&actor.user_id), batch)?;

    let final_folio = folio_assigned(&emitted);

    Ok(json!({
        "id": sale_id,
        "folio": final_folio,
        "total_cents": total,
        "paid_cents": total_paid,
        "change_cents": change,
    }))
}

/// Total tras el descuento del carrito; el descuento debe ser positivo o cero y menor al subtotal.
fn total_after_cart_discount(subtotal_cents: i64, discount_cents: i64) -> Result<i64> {
    if discount_cents < 0 || discount_cents >= subtotal_cents {
        return Err(CoreError::msg(
            "El descuento no puede superar el total del carrito.",
        ));
    }
    Ok(subtotal_cents - discount_cents)
}

/// Folio que asignó `emit_batch` a la venta (está en el evento de la venta).
fn folio_assigned(emitted: &[crate::model::Event]) -> String {
    emitted
        .first()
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

fn check_device_not_revoked(store: &Store) -> Result<()> {
    let is_revoked = store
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
            "Este equipo fue dado de baja y no puede realizar ventas.",
        ));
    }
    Ok(())
}

fn check_open_register_requirement(store: &Store) -> Result<Option<String>> {
    let req_open = store
        .conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'require_open_register'",
            [],
            |r| r.get::<_, String>(0),
        )
        .optional()?
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false);
    let open_sess = crate::ops::cash::open_session(store)?;
    if req_open && open_sess.is_none() {
        return Err(CoreError::msg(
            "No hay una caja abierta. Abra la caja con el fondo inicial antes de empezar a vender.",
        ));
    }
    Ok(open_sess.map(|(sid, _, _)| sid))
}

mod batch;
mod items;
mod payments;

use batch::build_sale_batch;
use items::{apply_cart_discount, prepare_sale_items};
use payments::parse_payments;

pub use super::sale_cancel::cancel_sale;
