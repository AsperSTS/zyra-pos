//! Operaciones de venta, pagos mixtos y cancelación (R18–R30).

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::{self, Actor, Permission};
use crate::error::{CoreError, Result};
use crate::events::payloads::{CreditOpenedPayload, SaleCompletedPayload, SalePaymentPayload};
use crate::events::{EventKind, NewEvent};
use crate::money::{allocate, line_total, Cents, Milli};
use crate::store::Store;

pub use super::cart::*;

pub const PAYMENT_CASH: &str = "efectivo";
pub const PAYMENT_CARD: &str = "tarjeta";
pub const PAYMENT_TRANSFER: &str = "transferencia";
pub const PAYMENT_CREDIT: &str = "fiado";
pub const PAYMENT_DEPOSIT: &str = "anticipo";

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
    if cart_disc < 0 || cart_disc >= subtotal_after_lines {
        return Err(CoreError::msg(
            "El descuento no puede superar el total del carrito.",
        ));
    }
    let total = subtotal_after_lines - cart_disc;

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

    let final_folio = emitted
        .first()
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
        "id": sale_id,
        "folio": final_folio,
        "total_cents": total,
        "paid_cents": total_paid,
        "change_cents": change,
    }))
}

fn check_device_not_revoked(store: &Store) -> Result<()> {
    let is_revoked = store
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

struct PreparedItem {
    item: SaleItemInput,
    name: String,
    code: String,
    unit: String,
    cost: Option<i64>,
    list_price: i64,
    gross: i64,
    line_disc: i64,
    subtotal: i64,
    promo_id: Option<String>,
}

fn prepare_sale_items(
    actor: &Actor,
    store: &Store,
    items: &[SaleItemInput],
    customer_id: Option<&str>,
) -> Result<(Vec<PreparedItem>, i64, i64)> {
    let mut prepared = Vec::new();
    let mut gross_sum: i64 = 0;
    let mut line_disc_sum: i64 = 0;

    for item in items {
        if item.qty_milli <= 0 {
            return Err(CoreError::msg("La cantidad debe ser mayor que cero."));
        }
        if item.unit_price_cents <= 0 {
            return Err(CoreError::msg("El precio no puede ser negativo o cero."));
        }

        let (name, code, unit, cost) = fetch_product_data(&store.conn, item)?;
        let u_norm = unit.trim().to_uppercase();
        let allow_fractional: bool = store
            .conn
            .query_row(
                "SELECT allow_fractional FROM units WHERE id = ?1 OR symbol = ?1",
                params![u_norm],
                |row| row.get::<_, i64>(0),
            )
            .map(|v| v != 0)
            .unwrap_or_else(|_| u_norm != "PZA" && u_norm != "PIEZA");
        if !allow_fractional && item.qty_milli % 1000 != 0 {
            return Err(CoreError::msg(format!(
                "La unidad {u_norm} no acepta decimales."
            )));
        }

        // R19, R25: Obtener precio de lista efectivo y exigir permiso y motivo si difiere
        let list_price_cents = match item.product_id.as_deref() {
            Some(pid) => crate::queries::stock::get_effective_price(&store.conn, pid, customer_id)?,
            None => item.unit_price_cents,
        };

        if item.unit_price_cents != list_price_cents {
            auth::require(actor, Permission::CambiarPrecio, store.clock.now_ms())?;
            let reason = item.price_override_reason.as_deref().unwrap_or("").trim();
            if reason.is_empty() {
                return Err(CoreError::msg(
                    "Debe indicar el motivo del cambio de precio (R19, R25).",
                ));
            }
        }

        let gross = line_total(Milli(item.qty_milli), Cents(item.unit_price_cents))?.0;
        let mut promo_id = None;
        let mut line_disc = item.discount_cents.unwrap_or(0);

        if item.discount_cents.is_none() {
            if let Ok(Some(res)) = crate::queries::promotions::evaluate_line_promotions(
                &store.conn,
                item.product_id.as_deref(),
                item.qty_milli,
                item.unit_price_cents,
                customer_id,
                store.clock.now_ms(),
            ) {
                promo_id = Some(res.promo_id);
                line_disc = res.discount_cents;
            }
        }

        if line_disc < 0 || (gross - line_disc) <= 0 {
            return Err(CoreError::msg(
                "Un descuento no puede dejar una línea en cero o menos.",
            ));
        }

        gross_sum += gross;
        line_disc_sum += line_disc;
        let subtotal = gross - line_disc;
        prepared.push(PreparedItem {
            item: item.clone(),
            name,
            code,
            unit: u_norm,
            cost,
            list_price: list_price_cents,
            gross,
            line_disc,
            subtotal,
            promo_id,
        });
    }
    Ok((prepared, gross_sum, line_disc_sum))
}

fn fetch_product_data(
    conn: &Connection,
    item: &SaleItemInput,
) -> Result<(String, String, String, Option<i64>)> {
    match item.product_id.as_deref() {
        Some(product_id) => {
            let found = conn
                .query_row(
                    "SELECT name, barcode, unit, cost_cents, active FROM products WHERE id = ?1",
                    params![product_id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get::<_, i64>(4)?,
                        ))
                    },
                )
                .optional()?;
            match found {
                Some((name, barcode, unit, cost, active)) => {
                    // R12: Rechazar productos inactivos
                    if active == 0 {
                        return Err(CoreError::msg(format!(
                            "El producto '{}' está inactivo y no se puede vender.",
                            name
                        )));
                    }
                    Ok((name, barcode, unit, cost))
                }
                None => Err(CoreError::msg("Uno de los productos ya no existe.")),
            }
        }
        None => Ok((
            item.name.clone().unwrap_or_else(|| "Producto".to_string()),
            item.code.clone().unwrap_or_default(),
            "PZA".to_string(),
            None,
        )),
    }
}

fn apply_cart_discount(
    prepared: Vec<PreparedItem>,
    cart_discount: i64,
    _subtotal: i64,
) -> Result<Vec<Value>> {
    let line_subtotals: Vec<i64> = prepared.iter().map(|p| p.subtotal).collect();
    let distributed: Vec<i64> = if cart_discount > 0 {
        let bases: Vec<Cents> = line_subtotals.iter().map(|&s| Cents(s)).collect();
        let alloc_cents = allocate(Cents(cart_discount), &bases)?;
        alloc_cents.into_iter().map(|c| c.0).collect()
    } else {
        vec![0; prepared.len()]
    };

    let mut out = Vec::new();
    for (i, p) in prepared.into_iter().enumerate() {
        let disc = p.line_disc + distributed[i];
        let subtotal = p.gross - disc;
        // R21: validar después de allocate que cada línea cumpla line_gross - line_discount > 0
        if subtotal <= 0 {
            return Err(CoreError::msg(
                "Un descuento no puede dejar una línea en cero o menos.",
            ));
        }
        out.push(json!({
            "id": Uuid::now_v7().to_string(),
            "product_id": p.item.product_id,
            "code": p.code,
            "name": p.name,
            "unit": p.unit,
            "qty_milli": p.item.qty_milli,
            "list_price": p.list_price,
            "list_price_cents": p.list_price,
            "unit_price_cents": p.item.unit_price_cents,
            "unit_cost_cents": p.cost,
            "discount_cents": disc,
            "subtotal_cents": subtotal,
            "price_override_reason": p.item.price_override_reason,
            "promo_id": p.promo_id,
        }));
    }
    Ok(out)
}

fn parse_payments(input: &SaleInput, total: i64) -> Result<(Vec<PaymentPartInput>, i64, i64, i64)> {
    let raw = match &input.payments {
        Some(p) if !p.is_empty() => p.clone(),
        _ => {
            let amount = if input.payment_method == PAYMENT_CASH || input.paid_cents > 0 {
                input.paid_cents
            } else {
                total
            };
            vec![PaymentPartInput {
                method: input.payment_method.clone(),
                amount_cents: amount,
                reference: None,
            }]
        }
    };

    let (mut non_cash, mut cash, mut fiado) = (0, 0, 0);
    for p in &raw {
        // R23: Rechazar pagos con monto menor o igual a cero
        if p.amount_cents <= 0 {
            return Err(CoreError::msg(
                "El monto de cada pago debe ser mayor que cero.",
            ));
        }
        match p.method.as_str() {
            PAYMENT_CASH => cash += p.amount_cents,
            PAYMENT_CREDIT => {
                fiado += p.amount_cents;
                non_cash += p.amount_cents;
            }
            PAYMENT_CARD | PAYMENT_TRANSFER | PAYMENT_DEPOSIT => non_cash += p.amount_cents,
            other => {
                return Err(CoreError::msg(format!(
                    "Forma de pago desconocida: {other}"
                )))
            }
        }
    }

    if non_cash > total {
        return Err(CoreError::msg(
            "Los pagos que no son en efectivo no pueden superar el total.",
        ));
    }
    let needed = total - non_cash;
    if cash < needed {
        return Err(CoreError::msg(
            "El pago es menor al total: el efectivo recibido no alcanza.",
        ));
    }
    if fiado > 0 && input.customer_id.as_deref().unwrap_or("").trim().is_empty() {
        return Err(CoreError::msg(
            "Indique el nombre del cliente para registrar la venta a fiado.",
        ));
    }

    Ok((raw, cash, non_cash, fiado))
}

#[allow(clippy::too_many_arguments)]
fn build_sale_batch(
    sale_id: &str,
    folio: &str,
    dev_id: String,
    sess_id: Option<String>,
    now: i64,
    gross: i64,
    line_disc: i64,
    cart_disc: i64,
    total: i64,
    paid: i64,
    change: i64,
    input: &SaleInput,
    items: Vec<Value>,
    payments: Vec<PaymentPartInput>,
    fiado: i64,
) -> Result<Vec<NewEvent>> {
    let payments_payload: Vec<Value> = payments
        .into_iter()
        .map(|p| {
            serde_json::to_value(SalePaymentPayload {
                method: p.method,
                amount: Cents(p.amount_cents),
                reference: p.reference,
            })
            .unwrap_or(Value::Null)
        })
        .collect();

    let sale = json!({
        "id": sale_id, "folio": folio, "device_id": dev_id, "cash_session_id": sess_id,
        "created_at": now, "subtotal_cents": gross - line_disc, "discount_cents": cart_disc,
        "total_cents": total, "paid_cents": paid, "change_cents": change,
        "payment_method": input.payment_method, "customer_id": input.customer_id,
        "note": input.note, "status": "cerrada",
    });

    let mut batch = vec![NewEvent {
        kind: EventKind::SaleCompleted.into(),
        payload: serde_json::to_value(SaleCompletedPayload {
            sale,
            items,
            payments: payments_payload,
        })?,
    }];

    if fiado > 0 {
        let customer_id = input.customer_id.as_deref().ok_or_else(|| {
            CoreError::msg("Indique el nombre del cliente para registrar la venta a fiado.")
        })?;
        batch.push(NewEvent {
            kind: EventKind::CreditOpened.into(),
            payload: serde_json::to_value(CreditOpenedPayload {
                credit_id: format!("ln_{}", Uuid::now_v7()),
                customer_id: customer_id.to_string(),
                sale_id: Some(sale_id.to_string()),
                term_type: "flexible".to_string(),
                principal_cents: Cents(fiado),
                down_payment_cents: Cents(0),
                installments_count: 1,
                frequency: "quincenal".to_string(),
                item_description: String::new(),
                notes: format!("Venta folio {}", folio),
                installments: Vec::new(),
            })?,
        });
    }
    Ok(batch)
}

pub use super::sale_cancel::cancel_sale;
