//! Validación de la forma de cada evento antes de guardarlo.

use super::*;

/// Valida en desarrollo que cualquier carga útil emitida cumpla con su struct tipado canónico.
pub fn validate_event_schema(
    kind: &str,
    raw_payload: &serde_json::Value,
) -> crate::error::Result<()> {
    use crate::error::CoreError;
    let upcasted = crate::events::upcast::upcast(kind, 1, raw_payload.clone());
    let payload = &upcasted;
    match kind {
        "user.created" => {
            serde_json::from_value::<UserCreatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "user.updated" => {
            serde_json::from_value::<UserUpdatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "user.pin_changed" => {
            serde_json::from_value::<UserPinChangedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "user.deactivated" => {
            serde_json::from_value::<UserDeactivatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "auth.session_started" => {
            serde_json::from_value::<AuthSessionStartedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "device.revoked" => {
            serde_json::from_value::<DeviceRevokedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "device.quarantine_resolved" => {
            serde_json::from_value::<DeviceQuarantineResolvedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "product.created" => {
            serde_json::from_value::<ProductCreatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "product.updated" => {
            serde_json::from_value::<ProductUpdatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "product.barcode_added" => {
            serde_json::from_value::<ProductBarcodeAddedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "product.barcode_removed" => {
            serde_json::from_value::<ProductBarcodeRemovedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "category.created" => {
            serde_json::from_value::<CategoryCreatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "unit.created" => {
            serde_json::from_value::<UnitCreatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "code_conflict.resolved" => {
            serde_json::from_value::<CodeConflictResolvedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "price.changed" => {
            serde_json::from_value::<PriceChangedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "price.scheduled" => {
            serde_json::from_value::<PriceScheduledPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "price.schedule_cancelled" => {
            serde_json::from_value::<PriceScheduleCancelledPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "stock.received" => {
            serde_json::from_value::<StockReceivedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "stock.adjusted" => {
            serde_json::from_value::<StockAdjustedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "stock.counted" => {
            serde_json::from_value::<StockCountedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "stock.loss" => {
            serde_json::from_value::<StockLossPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "sale.completed" => {
            serde_json::from_value::<SaleCompletedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "sale.cancelled" => {
            serde_json::from_value::<SaleCancelledPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "sale.refunded" => {
            serde_json::from_value::<SaleRefundedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "customer.upserted" | "customer.upsert" => {
            serde_json::from_value::<CustomerUpsertedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "credit.opened" => {
            serde_json::from_value::<CreditOpenedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "credit.payment" => {
            serde_json::from_value::<CreditPaymentPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "credit.adjusted" => {
            serde_json::from_value::<CreditAdjustedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "cash.opened" => {
            serde_json::from_value::<CashOpenedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "cash.closed" => {
            serde_json::from_value::<CashClosedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "cash.moved" => {
            serde_json::from_value::<CashMovedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "expense.recorded" => {
            serde_json::from_value::<ExpenseRecordedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "expense.voided" => {
            serde_json::from_value::<ExpenseVoidedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "settings.updated" => {
            serde_json::from_value::<SettingsUpdatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "revert.applied" => {
            serde_json::from_value::<RevertAppliedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "order.created" => {
            serde_json::from_value::<OrderCreatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "order.deposit_added" => {
            serde_json::from_value::<OrderDepositAddedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "order.ready" => {
            serde_json::from_value::<OrderReadyPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "order.delivered" => {
            serde_json::from_value::<OrderDeliveredPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "order.cancelled" => {
            serde_json::from_value::<OrderCancelledPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "promo.created" => {
            serde_json::from_value::<PromoCreatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "promo.updated" => {
            serde_json::from_value::<PromoUpdatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "promo.ended" => {
            serde_json::from_value::<PromoEndedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "customer.price_set" => {
            serde_json::from_value::<CustomerPriceSetPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "license.installed" => {
            serde_json::from_value::<LicenseInstalledPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "product.upsert" => {
            serde_json::from_value::<ProductUpsertPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "loan.granted" => {
            serde_json::from_value::<LoanGrantedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "loan.payment" => {
            serde_json::from_value::<LoanPaymentPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "payment.received" => {
            serde_json::from_value::<PaymentReceivedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        _ => {}
    }
    Ok(())
}
