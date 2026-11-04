//! Operaciones de venta y cancelación (R18–R30).

use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::{self, Actor, Permission};
use crate::error::{CoreError, Result};
use crate::events::NewEvent;
use crate::money::allocate;
use crate::now_ms;
use crate::store::Store;

pub const PAYMENT_CASH: &str = "efectivo";
pub const PAYMENT_CARD: &str = "tarjeta";
pub const PAYMENT_TRANSFER: &str = "transferencia";
pub const PAYMENT_CREDIT: &str = "fiado";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleItemInput {
    pub product_id: Option<String>,
    pub code: Option<String>,
    pub name: Option<String>,
    pub qty_milli: i64,
    pub unit_price_cents: i64,
    pub discount_cents: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleInput {
    pub items: Vec<SaleItemInput>,
    pub payment_method: String,
    #[serde(default)]
    pub paid_cents: i64,
    pub customer_id: Option<String>,
    #[serde(default)]
    pub discount_cents: i64,
    #[serde(default)]
    pub note: String,
}

pub fn create_sale(actor: &Actor, store: &mut Store, input: SaleInput) -> Result<Value> {
    auth::require(actor, Permission::Vender)?;

    // R62: Un equipo revocado deja de vender al enterarse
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
            "Este equipo fue dado de baja y no puede realizar ventas.",
        ));
    }

    if input.items.is_empty() {
        return Err(CoreError::msg("El carrito está vacío."));
    }
    match input.payment_method.as_str() {
        PAYMENT_CASH | PAYMENT_CARD | PAYMENT_TRANSFER | PAYMENT_CREDIT => {}
        other => {
            return Err(CoreError::msg(format!(
                "Forma de pago desconocida: {other}"
            )))
        }
    }

    // R28: Si require_open_register está activo, bloquear si no hay caja abierta
    let req_open: bool = store
        .conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'require_open_register'",
            [],
            |r| r.get::<_, String>(0),
        )
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false);
    let open_sess = crate::ops::cash::open_session(store)?;
    if req_open && open_sess.is_none() {
        return Err(CoreError::msg(
            "No hay una caja abierta. Abra la caja con el fondo inicial antes de empezar a vender.",
        ));
    }
    let cash_session_id = open_sess.map(|(sid, _, _)| sid);

    let mut prepared = Vec::new();
    let mut gross_sum: i64 = 0;
    let mut line_discount_sum: i64 = 0;

    for item in &input.items {
        if item.qty_milli <= 0 {
            return Err(CoreError::msg("La cantidad debe ser mayor que cero."));
        }
        if item.unit_price_cents < 0 {
            return Err(CoreError::msg("El precio no puede ser negativo."));
        }

        let (name, code, cost) = match item.product_id.as_deref() {
            Some(product_id) => {
                let found = store
                    .conn
                    .query_row(
                        "SELECT name, barcode, cost_cents FROM products WHERE id = ?1",
                        params![product_id],
                        |row| {
                            Ok((
                                row.get::<_, String>(0)?,
                                row.get::<_, String>(1)?,
                                row.get::<_, Option<i64>>(2)?,
                            ))
                        },
                    )
                    .optional()?;
                match found {
                    Some((name, code, cost)) => (name, code, cost),
                    None => return Err(CoreError::msg("Uno de los productos ya no existe.")),
                }
            }
            None => (
                item.name.clone().unwrap_or_else(|| "Producto".to_string()),
                item.code.clone().unwrap_or_default(),
                None,
            ),
        };

        let gross = (item.qty_milli * item.unit_price_cents + 500) / 1000;
        let line_discount = item.discount_cents.unwrap_or(0).clamp(0, gross);
        gross_sum += gross;
        line_discount_sum += line_discount;
        prepared.push((item, name, code, cost, gross, line_discount));
    }

    let cart_discount = input
        .discount_cents
        .clamp(0, (gross_sum - line_discount_sum).max(0));
    let weights: Vec<crate::money::Cents> =
        prepared.iter().map(|p| crate::money::Cents(p.4)).collect();
    let allocated = if cart_discount > 0 && !weights.is_empty() {
        allocate(crate::money::Cents(cart_discount), &weights)?
    } else {
        vec![crate::money::Cents(0); prepared.len()]
    };

    let mut total = 0i64;
    let mut items_payload = Vec::new();
    for (index, (item, name, code, cost, gross, line_discount)) in prepared.into_iter().enumerate()
    {
        let extra = allocated.get(index).map(|c| c.0).unwrap_or(0);
        let subtotal = (gross - line_discount - extra).max(0);
        total += subtotal;
        items_payload.push(json!({
            "id": Uuid::now_v7().to_string(),
            "product_id": item.product_id,
            "code": code,
            "name": name,
            "qty_milli": item.qty_milli,
            "unit_price_cents": item.unit_price_cents,
            "unit_cost_cents": cost,
            "discount_cents": line_discount + extra,
            "subtotal_cents": subtotal,
        }));
    }

    let (paid, change) = match input.payment_method.as_str() {
        PAYMENT_CREDIT => {
            if input.customer_id.as_deref().unwrap_or("").is_empty() {
                return Err(CoreError::msg("Un fiado necesita cliente."));
            }
            (0, 0)
        }
        PAYMENT_CASH => {
            if input.paid_cents < total {
                return Err(CoreError::msg("El efectivo recibido no alcanza."));
            }
            (input.paid_cents, input.paid_cents - total)
        }
        _ => (total, 0),
    };

    let now = now_ms();
    let sale_id = Uuid::now_v7().to_string();
    let folio = format!("{}-{:04}", store.short_code, store.peek_next_seq());
    let sale = json!({
        "id": sale_id,
        "folio": folio,
        "device_id": store.device_id,
        "cash_session_id": cash_session_id,
        "created_at": now,
        "subtotal_cents": gross_sum - line_discount_sum,
        "discount_cents": cart_discount,
        "total_cents": total,
        "paid_cents": paid,
        "change_cents": change,
        "payment_method": input.payment_method,
        "customer_id": input.customer_id,
        "note": input.note,
        "status": "cerrada",
    });

    store.emit_batch(
        Some(&actor.user_id),
        vec![NewEvent {
            kind: "sale.completed".into(),
            payload: json!({"sale": sale, "items": items_payload}),
        }],
    )?;

    Ok(json!({
        "id": sale_id,
        "folio": folio,
        "total_cents": total,
        "paid_cents": paid,
        "change_cents": change,
    }))
}

pub fn cancel_sale(actor: &Actor, store: &mut Store, sale_id: &str, reason: &str) -> Result<Value> {
    // R29, R60: Cancelar requiere permiso y reautenticación (step-up)
    auth::require(actor, Permission::CancelarVenta)?;

    let status = store
        .conn
        .query_row(
            "SELECT CASE WHEN EXISTS (SELECT 1 FROM sale_cancellations WHERE sale_id = ?1) THEN 'cancelada' ELSE status END FROM sales WHERE id = ?1",
            params![sale_id],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    match status.as_deref() {
        None => return Err(CoreError::msg("La venta no existe.")),
        Some("cancelada") => return Err(CoreError::msg("La venta ya está cancelada.")),
        _ => {}
    }

    store.emit_batch(
        Some(&actor.user_id),
        vec![NewEvent {
            kind: "sale.cancelled".into(),
            payload: json!({"sale_id": sale_id, "reason": reason}),
        }],
    )?;

    Ok(json!({"ok": true}))
}
