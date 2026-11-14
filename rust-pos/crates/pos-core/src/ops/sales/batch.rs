//! Armado del lote de eventos de una venta (se guarda todo junto o nada).

use serde_json::{json, Value};
use uuid::Uuid;

use super::*;
use crate::error::{CoreError, Result};
use crate::events::payloads::{CreditOpenedPayload, SaleCompletedPayload, SalePaymentPayload};
use crate::events::{EventKind, NewEvent};
use crate::money::Cents;

/// Pagos de la venta tal como van en el evento. Un pago que no se pueda serializar es un error,
/// no un `null` silencioso.
fn payments_to_json(payments: Vec<PaymentPartInput>) -> Result<Vec<Value>> {
    payments
        .into_iter()
        .map(|p| {
            Ok(serde_json::to_value(SalePaymentPayload {
                method: p.method,
                amount: Cents(p.amount_cents),
                reference: p.reference,
            })?)
        })
        .collect()
}

/// Crédito flexible que abre la parte a fiado de la venta (exige cliente).
fn fiado_credit_event(
    sale_id: &str,
    folio: &str,
    customer_id: Option<&str>,
    fiado_cents: i64,
) -> Result<NewEvent> {
    let customer_id = customer_id.ok_or_else(|| {
        CoreError::msg("Indique el nombre del cliente para registrar la venta a fiado.")
    })?;
    Ok(NewEvent {
        kind: EventKind::CreditOpened.into(),
        payload: serde_json::to_value(CreditOpenedPayload {
            credit_id: format!("ln_{}", Uuid::now_v7()),
            customer_id: customer_id.to_string(),
            sale_id: Some(sale_id.to_string()),
            term_type: "flexible".to_string(),
            principal_cents: Cents(fiado_cents),
            down_payment_cents: Cents(0),
            installments_count: 1,
            frequency: "quincenal".to_string(),
            item_description: String::new(),
            // El folio se asigna al guardar el lote, así que aquí llega vacío. El crédito queda
            // ligado por `sale_id` y `queries::credits` completa la nota con el folio real.
            notes: format!("Venta folio {}", folio),
            installments: Vec::new(),
        })?,
    })
}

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
    let payments_payload = payments_to_json(payments)?;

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
        batch.push(fiado_credit_event(
            sale_id,
            folio,
            input.customer_id.as_deref(),
            fiado,
        )?);
    }
    Ok(batch)
}
