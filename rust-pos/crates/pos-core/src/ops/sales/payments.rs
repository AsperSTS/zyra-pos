//! Formas de pago de la venta: validación y cuánto es efectivo, no efectivo y fiado.

use super::*;
use crate::error::{CoreError, Result};

/// Pagos tal como se pidieron; si no vino ninguno, uno solo con la forma de pago de la venta
/// (el efectivo recibido, o el total cuando no es efectivo).
fn payment_parts(input: &SaleInput, total: i64) -> Vec<PaymentPartInput> {
    match &input.payments {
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
    }
}

pub(super) fn parse_payments(
    input: &SaleInput,
    total: i64,
) -> Result<(Vec<PaymentPartInput>, i64, i64, i64)> {
    let raw = payment_parts(input, total);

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
            PAYMENT_CARD | PAYMENT_TRANSFER => non_cash += p.amount_cents,
            // R18: el anticipo solo paga al liquidar un apartado o encargo; en una venta de
            // mostrador sería dinero que nadie recibió.
            PAYMENT_DEPOSIT => {
                return Err(CoreError::msg(
                    "El anticipo solo se usa al entregar un pedido, no en una venta de mostrador.",
                ))
            }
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
