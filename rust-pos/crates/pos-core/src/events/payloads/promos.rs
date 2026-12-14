//! Promociones y precios por cliente (D).

use serde::{Deserialize, Serialize};

use crate::money::Cents;

// ==========================================
// 12. Promociones (D)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromoCreatedPayload {
    pub promo_id: String,
    pub name: String,
    pub kind: String,
    pub rule_payload: serde_json::Value,
    pub start_at: Option<i64>,
    pub end_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromoUpdatedPayload {
    pub promo_id: String,
    pub fields: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromoEndedPayload {
    pub promo_id: String,
    pub ended_at: i64,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromoDeletedPayload {
    pub promo_id: String,
    pub deleted_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomerPriceSetPayload {
    pub customer_id: String,
    pub product_id: String,
    pub special_price_cents: Cents,
}
