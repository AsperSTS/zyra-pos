//! Devoluciones de mercancía y reembolsos atómicos (R31–R34a).

use std::collections::HashSet;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::{self, Actor, Permission};
use crate::error::{CoreError, Result};
use crate::events::payloads::{
    CashMovedPayload, CreditAdjustedPayload, SaleRefundLinePayload, SaleRefundedPayload,
};
use crate::events::{EventKind, NewEvent};
use crate::money::{Cents, Milli};
use crate::ops::cash::{open_session, CASH_MOVE_OUT};
use crate::queries::returns::sale_for_return;
use crate::store::Store;

pub const REFUND_REASON_REGRET: &str = "arrepentimiento";
pub const REFUND_REASON_DAMAGED: &str = "defecto";
pub const REFUND_REASON_EXCHANGE: &str = "cambio";
pub const REFUND_REASON_BILLING_ERROR: &str = "error_cobro";
pub const REFUND_REASON_OTHER: &str = "otro";

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RefundItemInput {
    pub sale_item_id: String,
    pub qty_milli: i64,
    pub restock: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RegisterRefundInput {
    pub sale_id: String,
    pub items: Vec<RefundItemInput>,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub reason_code: Option<String>,
    pub method: Option<String>,
}

// R33: Acotar la devolución a lo pagado menos lo ya devuelto
pub fn calculate_line_refund(
    paid_cents: i64,
    refunded_cents: i64,
    total_qty_milli: i64,
    available_qty_milli: i64,
    return_qty_milli: i64,
) -> i64 {
    if total_qty_milli <= 0 || return_qty_milli <= 0 {
        return 0;
    }
    let max_refundable = (paid_cents - refunded_cents).max(0);
    if return_qty_milli >= available_qty_milli {
        return max_refundable;
    }
    let line = (paid_cents * return_qty_milli * 2 + total_qty_milli) / (2 * total_qty_milli);
    line.min(max_refundable)
}

pub fn register_refund(
    actor: &Actor,
    store: &mut Store,
    input: RegisterRefundInput,
) -> Result<Value> {
    auth::require(actor, Permission::CancelarVenta, store.clock.now_ms())?;

    if input.items.is_empty() {
        return Err(CoreError::msg(
            "Elija qué artículos se devuelven y en qué cantidad.",
        ));
    }

    let sale_data = sale_for_return(&store.conn, &input.sale_id)?;
    let (processed_lines, total_refund) = prepare_refund_lines(&sale_data, &input.items)?;
    if total_refund <= 0 {
        return Err(CoreError::msg("La devolución no puede ser de cero."));
    }

    let folio = sale_data["folio"].as_str().unwrap_or("");
    let mut batch = Vec::new();
    let refund_id = format!("ref_{}", Uuid::now_v7());

    let (credit_part, cash_part, final_method) = resolve_refund_funding(
        store,
        &input.sale_id,
        total_refund,
        input.method.as_deref(),
        &mut batch,
        folio,
    )?;

    batch.insert(
        0,
        NewEvent {
            kind: EventKind::SaleRefunded.into(),
            payload: serde_json::to_value(SaleRefundedPayload {
                refund_id: refund_id.clone(),
                sale_id: input.sale_id.clone(),
                amount_cents: Cents(total_refund),
                lines: processed_lines,
                method: final_method.clone(),
                note: if input.reason.trim().is_empty() {
                    None
                } else {
                    Some(input.reason.trim().to_string())
                },
                credit_cents: Some(Cents(credit_part)),
                cash_cents: Some(Cents(cash_part)),
                reason_code: Some(
                    input
                        .reason_code
                        .clone()
                        .unwrap_or_else(|| REFUND_REASON_OTHER.to_string()),
                ),
            })?,
        },
    );

    store.emit_batch(Some(&actor.user_id), batch)?;

    Ok(json!({
        "refundId": refund_id,
        "saleId": input.sale_id,
        "totalCents": total_refund,
        "creditCents": credit_part,
        "cashCents": cash_part,
        "method": final_method,
    }))
}

fn prepare_refund_lines(
    sale_data: &Value,
    items: &[RefundItemInput],
) -> Result<(Vec<SaleRefundLinePayload>, i64)> {
    let lines_arr = sale_data["lines"]
        .as_array()
        .ok_or_else(|| CoreError::msg("Datos de partidas inválidos."))?;

    let mut seen_items = HashSet::new();
    let mut processed = Vec::new();
    let mut total_refund: i64 = 0;

    for req in items {
        if !seen_items.insert(&req.sale_item_id) {
            return Err(CoreError::msg(
                "No se puede incluir la misma partida más de una vez en la devolución.",
            ));
        }
        if req.qty_milli <= 0 {
            return Err(CoreError::msg(
                "La cantidad a devolver debe ser mayor a cero.",
            ));
        }
        let line = lines_arr
            .iter()
            .find(|l| l["saleItemId"].as_str() == Some(&req.sale_item_id))
            .ok_or_else(|| CoreError::msg("Una de las partidas no pertenece a esta venta."))?;

        let available_qty = line["availableQtyMilli"].as_i64().unwrap_or(0);
        let name = line["name"].as_str().unwrap_or("artículo");
        if req.qty_milli > available_qty {
            return Err(CoreError::msg(format!(
                "De '{}' sólo quedan disponibles {} para devolver.",
                name,
                Milli(available_qty)
            )));
        }

        let paid = line["paidCents"].as_i64().unwrap_or(0);
        let refunded_amt = line["refundedAmountCents"].as_i64().unwrap_or(0);
        let orig_qty = line["qtyMilli"].as_i64().unwrap_or(0);

        let line_amount =
            calculate_line_refund(paid, refunded_amt, orig_qty, available_qty, req.qty_milli);
        total_refund += line_amount;

        processed.push(SaleRefundLinePayload {
            sale_item_id: Some(req.sale_item_id.clone()),
            product_id: line["productId"].as_str().map(String::from),
            qty_milli: Milli(req.qty_milli),
            amount_cents: Cents(line_amount),
            restocked: req.restock,
        });
    }
    Ok((processed, total_refund))
}

/// Parte de la devolución que reduce el fiado pendiente de la venta (evento de ajuste de crédito).
fn refund_credit_part(
    store: &Store,
    sale_id: &str,
    total_refund: i64,
    folio: &str,
    batch: &mut Vec<NewEvent>,
) -> Result<i64> {
    let Some((credit_id, cust_id, pending_cents)) = get_sale_credit_info(&store.conn, sale_id)?
    else {
        return Ok(0);
    };
    if pending_cents <= 0 {
        return Ok(0);
    }
    let credit_part = total_refund.min(pending_cents);
    batch.push(NewEvent {
        kind: EventKind::CreditAdjusted.into(),
        payload: serde_json::to_value(CreditAdjustedPayload {
            adjustment_id: format!("adj_{}", Uuid::now_v7()),
            credit_id,
            customer_id: cust_id,
            delta_cents: Cents(-credit_part),
            reason: format!("Devolución venta {}", folio),
        })?,
    });
    Ok(credit_part)
}

/// Saca de la caja abierta el efectivo devuelto (R33, R34a: nunca más que el efectivo neto cobrado).
fn refund_cash_out(
    store: &Store,
    sale_id: &str,
    amount: i64,
    folio: &str,
    batch: &mut Vec<NewEvent>,
) -> Result<()> {
    let net_cash_available = get_sale_net_cash(&store.conn, sale_id)?;
    if amount > net_cash_available {
        return Err(CoreError::msg(format!(
            "No se puede devolver en efectivo ({}) más del efectivo neto cobrado en esta venta ({}). Registre la devolución por transferencia.",
            Cents(amount),
            Cents(net_cash_available),
        )));
    }
    let session = open_session(store)?
        .ok_or_else(|| CoreError::msg("Se requiere una caja abierta para devolver efectivo."))?;
    batch.push(NewEvent {
        kind: EventKind::CashMoved.into(),
        payload: serde_json::to_value(CashMovedPayload {
            move_id: format!("cm_{}", Uuid::now_v7()),
            session_id: session.0.clone(),
            kind: CASH_MOVE_OUT.to_string(),
            amount_cents: Cents(amount),
            reason: format!("Devolución venta {}", folio),
            authorized_by: None,
        })?,
    });
    Ok(())
}

fn resolve_refund_funding(
    store: &Store,
    sale_id: &str,
    total_refund: i64,
    preferred_method: Option<&str>,
    batch: &mut Vec<NewEvent>,
    folio: &str,
) -> Result<(i64, i64, String)> {
    let credit_part = refund_credit_part(store, sale_id, total_refund, folio, batch)?;
    let remaining = total_refund - credit_part;

    let is_credit_sale = check_sale_has_credit(&store.conn, sale_id)?;
    if is_credit_sale && remaining > 0 && !check_sale_has_cash(&store.conn, sale_id)? {
        return Err(CoreError::msg(
            "La devolución supera el saldo pendiente del fiado.",
        ));
    }

    let (cash_part, final_method) = match preferred_method {
        // R34a: fuera del efectivo, lo único que el cajero puede elegir es transferencia.
        Some(m) if m != "efectivo" && m != "transferencia" => {
            return Err(CoreError::msg(
                "La devolución solo puede ser en efectivo o por transferencia.",
            ))
        }
        // Todo bajó la deuda del fiado: no salió dinero por ningún medio.
        Some("transferencia") if remaining > 0 => (0, "transferencia".to_string()),
        _ if remaining > 0 => {
            refund_cash_out(store, sale_id, remaining, folio, batch)?;
            (remaining, "efectivo".to_string())
        }
        _ => (0, "fiado".to_string()),
    };

    Ok((credit_part, cash_part, final_method))
}

fn get_sale_credit_info(conn: &Connection, sale_id: &str) -> Result<Option<(String, String, i64)>> {
    let credit = conn
        .query_row(
            "SELECT credit_id, customer_id, principal_cents FROM credits WHERE sale_id = ?1",
            params![sale_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            },
        )
        .optional()?;

    let (credit_id, cust_id, principal) = match credit {
        Some(c) => c,
        None => return Ok(None),
    };

    let paid: i64 = conn.query_row(
        "SELECT COALESCE(SUM(amount_cents), 0) FROM credit_payments WHERE credit_id = ?1",
        params![credit_id],
        |r| r.get(0),
    )?;

    let adjustments: i64 = conn.query_row(
        "SELECT COALESCE(SUM(delta_cents), 0) FROM credit_adjustments WHERE credit_id = ?1",
        params![credit_id],
        |r| r.get(0),
    )?;

    let pending = principal - paid + adjustments;
    Ok(Some((credit_id, cust_id, pending.max(0))))
}

fn check_sale_has_credit(conn: &Connection, sale_id: &str) -> Result<bool> {
    let has: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM credits WHERE sale_id = ?1) OR EXISTS(SELECT 1 FROM sale_payments WHERE sale_id = ?1 AND method = 'fiado')",
            params![sale_id],
            |r| r.get(0),
        )?;
    Ok(has)
}

fn check_sale_has_cash(conn: &Connection, sale_id: &str) -> Result<bool> {
    let has: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sale_payments WHERE sale_id = ?1 AND method = 'efectivo') OR EXISTS(SELECT 1 FROM sales WHERE id = ?1 AND payment_method = 'efectivo')",
            params![sale_id],
            |r| r.get(0),
        )?;
    Ok(has)
}

/// Efectivo que la venta dejó en caja: lo recibido menos el cambio y lo ya devuelto en efectivo.
pub(crate) fn get_sale_net_cash(conn: &Connection, sale_id: &str) -> Result<i64> {
    let has_payments: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sale_payments WHERE sale_id = ?1)",
        params![sale_id],
        |r| r.get(0),
    )?;

    let net_collected: i64 = if has_payments {
        let cash_paid: i64 = conn.query_row(
            "SELECT COALESCE(SUM(amount_cents), 0) FROM sale_payments WHERE sale_id = ?1 AND method = 'efectivo'",
            params![sale_id],
            |r| r.get(0),
        )?;
        let change: i64 = conn.query_row(
            "SELECT COALESCE(change_cents, 0) FROM sales WHERE id = ?1",
            params![sale_id],
            |r| r.get(0),
        )?;
        (cash_paid - change).max(0)
    } else {
        let (method, total): (String, i64) = conn.query_row(
            "SELECT payment_method, total_cents FROM sales WHERE id = ?1",
            params![sale_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if method == "efectivo" {
            total.max(0)
        } else {
            0
        }
    };

    let refunded_cash: i64 = conn.query_row(
        "SELECT COALESCE(SUM(amount_cents), 0) FROM sale_refunds WHERE sale_id = ?1 AND method = 'efectivo'",
        params![sale_id],
        |r| r.get(0),
    )?;

    Ok((net_collected - refunded_cash).max(0))
}
