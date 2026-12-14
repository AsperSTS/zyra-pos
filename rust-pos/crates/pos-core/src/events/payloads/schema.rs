//! Validación de la forma de cada evento antes de guardarlo.

use serde::de::DeserializeOwned;
use serde_json::Value;

use super::*;
use crate::error::{CoreError, Result};

/// Comprueba que la carga útil se pueda leer como su struct tipado canónico.
fn check<T: DeserializeOwned>(kind: &str, payload: &Value) -> Result<()> {
    serde_json::from_value::<T>(payload.clone())
        .map(|_| ())
        .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))
}

type Validator = fn(&str, &Value) -> Result<()>;

/// El validador de cada tipo de evento; los tipos sin struct canónico no se validan.
fn validator_for(kind: &str) -> Option<Validator> {
    match kind {
        "user.created" => Some(check::<UserCreatedPayload>),
        "user.updated" => Some(check::<UserUpdatedPayload>),
        "user.pin_changed" => Some(check::<UserPinChangedPayload>),
        "user.deactivated" => Some(check::<UserDeactivatedPayload>),
        "auth.session_started" => Some(check::<AuthSessionStartedPayload>),
        "device.revoked" => Some(check::<DeviceRevokedPayload>),
        "device.quarantine_resolved" => Some(check::<DeviceQuarantineResolvedPayload>),
        "product.created" => Some(check::<ProductCreatedPayload>),
        "product.updated" => Some(check::<ProductUpdatedPayload>),
        "product.barcode_added" => Some(check::<ProductBarcodeAddedPayload>),
        "product.barcode_removed" => Some(check::<ProductBarcodeRemovedPayload>),
        "category.created" => Some(check::<CategoryCreatedPayload>),
        "unit.created" => Some(check::<UnitCreatedPayload>),
        "code_conflict.resolved" => Some(check::<CodeConflictResolvedPayload>),
        "price.changed" => Some(check::<PriceChangedPayload>),
        "price.scheduled" => Some(check::<PriceScheduledPayload>),
        "price.schedule_cancelled" => Some(check::<PriceScheduleCancelledPayload>),
        "stock.received" => Some(check::<StockReceivedPayload>),
        "stock.adjusted" => Some(check::<StockAdjustedPayload>),
        "stock.counted" => Some(check::<StockCountedPayload>),
        "stock.loss" => Some(check::<StockLossPayload>),
        "sale.completed" => Some(check::<SaleCompletedPayload>),
        "sale.cancelled" => Some(check::<SaleCancelledPayload>),
        "sale.refunded" => Some(check::<SaleRefundedPayload>),
        "customer.upserted" | "customer.upsert" => Some(check::<CustomerUpsertedPayload>),
        "credit.opened" => Some(check::<CreditOpenedPayload>),
        "credit.payment" => Some(check::<CreditPaymentPayload>),
        "credit.adjusted" => Some(check::<CreditAdjustedPayload>),
        "cash.opened" => Some(check::<CashOpenedPayload>),
        "cash.closed" => Some(check::<CashClosedPayload>),
        "cash.moved" => Some(check::<CashMovedPayload>),
        "expense.recorded" => Some(check::<ExpenseRecordedPayload>),
        "expense.voided" => Some(check::<ExpenseVoidedPayload>),
        "settings.updated" => Some(check::<SettingsUpdatedPayload>),
        "revert.applied" => Some(check::<RevertAppliedPayload>),
        "order.created" => Some(check::<OrderCreatedPayload>),
        "order.deposit_added" => Some(check::<OrderDepositAddedPayload>),
        "order.ready" => Some(check::<OrderReadyPayload>),
        "order.delivered" => Some(check::<OrderDeliveredPayload>),
        "order.cancelled" => Some(check::<OrderCancelledPayload>),
        "promo.created" => Some(check::<PromoCreatedPayload>),
        "promo.updated" => Some(check::<PromoUpdatedPayload>),
        "promo.ended" => Some(check::<PromoEndedPayload>),
        "promo.deleted" => Some(check::<PromoDeletedPayload>),
        "customer.price_set" => Some(check::<CustomerPriceSetPayload>),
        "license.installed" => Some(check::<LicenseInstalledPayload>),
        "product.upsert" => Some(check::<ProductUpsertPayload>),
        "loan.granted" => Some(check::<LoanGrantedPayload>),
        "loan.payment" => Some(check::<LoanPaymentPayload>),
        "payment.received" => Some(check::<PaymentReceivedPayload>),
        _ => None,
    }
}

/// Valida en desarrollo que cualquier carga útil emitida cumpla con su struct tipado canónico.
pub fn validate_event_schema(kind: &str, raw_payload: &Value) -> Result<()> {
    let payload = crate::events::upcast::upcast(kind, 1, raw_payload.clone());
    validator_for(kind).map_or(Ok(()), |validate| validate(kind, &payload))
}
