//! DTOs para el dominio de promociones (R71).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PromotionItem {
    pub id: String,
    pub name: String,
    pub kind: String,
    #[ts(type = "Record<string, unknown>")]
    pub rule_payload: Value,
    pub start_at: Option<i64>,
    pub end_at: Option<i64>,
    pub ended_at: Option<i64>,
    pub is_active: bool,
    pub created_at: i64,
    pub product_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CustomerSpecialPriceItem {
    pub customer_id: String,
    pub product_id: String,
    pub special_price_cents: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct CreatePromotionInput {
    pub name: String,
    pub kind: String,
    #[ts(type = "Record<string, unknown>")]
    pub rule_payload: Value,
    #[serde(default)]
    pub start_at: Option<i64>,
    #[serde(default)]
    pub end_at: Option<i64>,
    #[serde(default)]
    pub product_ids: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct EndPromotionInput {
    pub promo_id: String,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct SetCustomerPriceInput {
    pub customer_id: String,
    pub product_id: String,
    pub special_price_cents: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LinePromotionResult {
    pub promo_id: String,
    pub promo_name: String,
    pub promo_kind: String,
    pub discount_cents: i64,
    pub net_unit_price_cents: i64,
}
