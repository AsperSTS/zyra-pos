//! Catálogo de eventos v2 y tipos asociados.

pub mod payloads;
pub mod upcast;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// Identificador de tipo de evento canónico en Zyra.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum EventKind {
    // 1. Usuarios y Sesión (P)
    UserCreated,
    UserUpdated,
    UserPinChanged,
    UserDeactivated,
    AuthSessionStarted,

    // 2. Dispositivos (P)
    DeviceRevoked,
    DeviceQuarantineResolved,

    // 3. Catálogo (P)
    ProductCreated,
    ProductUpdated,
    ProductBarcodeAdded,
    ProductBarcodeRemoved,
    CategoryCreated,
    UnitCreated,
    CodeConflictResolved,

    // 4. Precios (P)
    PriceChanged,
    PriceScheduled,
    PriceScheduleCancelled,

    // 5. Stock e Inventario (P)
    StockReceived,
    StockAdjusted,
    StockCounted,
    StockLoss,

    // 6. Ventas (P)
    SaleCompleted,
    SaleCancelled,
    SaleRefunded,

    // 7. Clientes y Crédito (P)
    CustomerUpserted,
    CreditOpened,
    CreditPayment,
    CreditAdjusted,

    // 8. Caja y Gastos (P)
    CashOpened,
    CashClosed,
    CashMoved,
    ExpenseRecorded,
    ExpenseVoided,

    // 9. Configuración (P)
    SettingsUpdated,

    // 10. Reversión (D)
    RevertApplied,

    // 11. Pedidos (D)
    OrderCreated,
    OrderDepositAdded,
    OrderReady,
    OrderDelivered,
    OrderCancelled,

    // 12. Promociones (D)
    PromoCreated,
    PromoUpdated,
    PromoEnded,
    PromoDeleted,
    CustomerPriceSet,

    // 13. Licencia (D)
    LicenseInstalled,

    // Eventos futuros desconocidos
    // Heredados: la app los sigue emitiendo y están en logs reales. Nunca se renombran.
    ProductUpsert,
    CustomerUpsert,
    LoanGranted,
    LoanPayment,
    PaymentReceived,
    Unknown(String),
}

impl EventKind {
    pub fn as_str(&self) -> &str {
        match self {
            Self::UserCreated => "user.created",
            Self::UserUpdated => "user.updated",
            Self::UserPinChanged => "user.pin_changed",
            Self::UserDeactivated => "user.deactivated",
            Self::AuthSessionStarted => "auth.session_started",
            Self::DeviceRevoked => "device.revoked",
            Self::DeviceQuarantineResolved => "device.quarantine_resolved",
            Self::ProductCreated => "product.created",
            Self::ProductUpdated => "product.updated",
            Self::ProductBarcodeAdded => "product.barcode_added",
            Self::ProductBarcodeRemoved => "product.barcode_removed",
            Self::CategoryCreated => "category.created",
            Self::UnitCreated => "unit.created",
            Self::CodeConflictResolved => "code_conflict.resolved",
            Self::PriceChanged => "price.changed",
            Self::PriceScheduled => "price.scheduled",
            Self::PriceScheduleCancelled => "price.schedule_cancelled",
            Self::StockReceived => "stock.received",
            Self::StockAdjusted => "stock.adjusted",
            Self::StockCounted => "stock.counted",
            Self::StockLoss => "stock.loss",
            Self::SaleCompleted => "sale.completed",
            Self::SaleCancelled => "sale.cancelled",
            Self::SaleRefunded => "sale.refunded",
            Self::CustomerUpserted => "customer.upserted",
            Self::CreditOpened => "credit.opened",
            Self::CreditPayment => "credit.payment",
            Self::CreditAdjusted => "credit.adjusted",
            Self::CashOpened => "cash.opened",
            Self::CashClosed => "cash.closed",
            Self::CashMoved => "cash.moved",
            Self::ExpenseRecorded => "expense.recorded",
            Self::ExpenseVoided => "expense.voided",
            Self::SettingsUpdated => "settings.updated",
            Self::RevertApplied => "revert.applied",
            Self::OrderCreated => "order.created",
            Self::OrderDepositAdded => "order.deposit_added",
            Self::OrderReady => "order.ready",
            Self::OrderDelivered => "order.delivered",
            Self::OrderCancelled => "order.cancelled",
            Self::PromoCreated => "promo.created",
            Self::PromoUpdated => "promo.updated",
            Self::PromoEnded => "promo.ended",
            Self::PromoDeleted => "promo.deleted",
            Self::CustomerPriceSet => "customer.price_set",
            Self::LicenseInstalled => "license.installed",
            Self::ProductUpsert => "product.upsert",
            Self::CustomerUpsert => "customer.upsert",
            Self::LoanGranted => "loan.granted",
            Self::LoanPayment => "loan.payment",
            Self::PaymentReceived => "payment.received",
            Self::Unknown(s) => s.as_str(),
        }
    }
}

impl From<&str> for EventKind {
    fn from(s: &str) -> Self {
        match s {
            "user.created" => Self::UserCreated,
            "user.updated" => Self::UserUpdated,
            "user.pin_changed" => Self::UserPinChanged,
            "user.deactivated" => Self::UserDeactivated,
            "auth.session_started" => Self::AuthSessionStarted,
            "device.revoked" => Self::DeviceRevoked,
            "device.quarantine_resolved" => Self::DeviceQuarantineResolved,
            "product.created" => Self::ProductCreated,
            "product.updated" => Self::ProductUpdated,
            "product.barcode_added" => Self::ProductBarcodeAdded,
            "product.barcode_removed" => Self::ProductBarcodeRemoved,
            "category.created" => Self::CategoryCreated,
            "unit.created" => Self::UnitCreated,
            "code_conflict.resolved" => Self::CodeConflictResolved,
            "price.changed" => Self::PriceChanged,
            "price.scheduled" => Self::PriceScheduled,
            "price.schedule_cancelled" => Self::PriceScheduleCancelled,
            "stock.received" => Self::StockReceived,
            "stock.adjusted" => Self::StockAdjusted,
            "stock.counted" => Self::StockCounted,
            "stock.loss" => Self::StockLoss,
            "sale.completed" => Self::SaleCompleted,
            "sale.cancelled" => Self::SaleCancelled,
            "sale.refunded" => Self::SaleRefunded,
            "customer.upserted" => Self::CustomerUpserted,
            "credit.opened" => Self::CreditOpened,
            "credit.payment" => Self::CreditPayment,
            "credit.adjusted" => Self::CreditAdjusted,
            "cash.opened" => Self::CashOpened,
            "cash.closed" => Self::CashClosed,
            "cash.moved" => Self::CashMoved,
            "expense.recorded" => Self::ExpenseRecorded,
            "expense.voided" => Self::ExpenseVoided,
            "settings.updated" => Self::SettingsUpdated,
            "revert.applied" => Self::RevertApplied,
            "order.created" => Self::OrderCreated,
            "order.deposit_added" => Self::OrderDepositAdded,
            "order.ready" => Self::OrderReady,
            "order.delivered" => Self::OrderDelivered,
            "order.cancelled" => Self::OrderCancelled,
            "promo.created" => Self::PromoCreated,
            "promo.updated" => Self::PromoUpdated,
            "promo.ended" => Self::PromoEnded,
            "promo.deleted" => Self::PromoDeleted,
            "customer.price_set" => Self::CustomerPriceSet,
            "license.installed" => Self::LicenseInstalled,
            "product.upsert" => Self::ProductUpsert,
            "customer.upsert" => Self::CustomerUpsert,
            "loan.granted" => Self::LoanGranted,
            "loan.payment" => Self::LoanPayment,
            "payment.received" => Self::PaymentReceived,
            other => Self::Unknown(other.to_string()),
        }
    }
}

impl fmt::Display for EventKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl Serialize for EventKind {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for EventKind {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        Ok(EventKind::from(s.as_str()))
    }
}

impl From<EventKind> for String {
    fn from(k: EventKind) -> Self {
        k.as_str().to_string()
    }
}

/// Envoltura canónica de un evento persistido en el registro inmutable (R66).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventEnvelope {
    pub id: String,
    pub device_id: String,
    pub store_id: String,
    pub seq: i64,
    pub hlc: String,
    pub kind: EventKind,
    pub schema_ver: i32,
    pub actor_id: String,
    pub payload: serde_json::Value,
    pub prev_hash: String,
    pub hash: String,
    pub created_at: i64,
}

/// Evento nuevo por emitir antes de asignarle hash y secuencia.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewEvent {
    pub kind: String,
    pub payload: serde_json::Value,
}

impl NewEvent {
    pub fn new(kind: impl Into<String>, payload: serde_json::Value) -> Self {
        Self {
            kind: kind.into(),
            payload,
        }
    }
}

#[cfg(test)]
mod tests;
