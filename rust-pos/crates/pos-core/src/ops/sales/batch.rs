//! Armado del lote de eventos de una venta (se guarda todo junto o nada).

use serde_json::{json, Value};
use uuid::Uuid;

use super::*;
use crate::error::{CoreError, Result};
use crate::events::payloads::{CreditOpenedPayload, SaleCompletedPayload, SalePaymentPayload};
use crate::events::{EventKind, NewEvent};
use crate::money::Cents;

#[allow(clippy::too_many_arguments)]
pub(super) fn build_sale_batch(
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
