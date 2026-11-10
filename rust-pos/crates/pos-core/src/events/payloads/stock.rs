//! Stock e inventario (P).

use serde::{Deserialize, Serialize};

use crate::money::{Cents, Milli};

// ==========================================
// 5. Stock e Inventario (P)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StockReceivedPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub move_id: Option<String>,
    pub product_id: String,
    pub qty_milli: Milli,
    pub unit_cost_cents: Option<Cents>,
    pub supplier: Option<String>,
    pub reference: Option<String>,
    pub note: Option<String>,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StockAdjustedPayload {
    pub move_id: String,
    pub product_id: String,
    pub delta_milli: Milli,
    pub reason: String,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StockCountedPayload {
    pub move_id: String,
    pub product_id: String,
    pub counted_milli: Milli,
    pub previous_milli: Milli,
    pub reason: String,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StockLossPayload {
    pub move_id: String,
    pub product_id: String,
    pub qty_milli: Milli,
    pub reason: String,
    pub note: Option<String>,
}
