//! Ventas, cancelaciones y devoluciones (P).

use serde::{Deserialize, Serialize};

use crate::money::{Cents, Milli};

// ==========================================
// 6. Ventas (P)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalePaymentPayload {
    pub method: String,
    pub amount: Cents,
    pub reference: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaleItemPayload {
    pub item_id: String,
    pub product_id: Option<String>,
    pub code: String,
    pub name: String,
    pub unit: String,
    pub qty: Milli,
    pub list_price: Cents,
    pub unit_price: Cents,
    pub unit_cost: Option<Cents>,
    pub discount: Cents,
    pub subtotal: Cents,
    pub price_override_reason: Option<String>,
    pub promo_id: Option<String>,
    pub tax_rate_bp: Option<i64>,
}

/// Forma canónica de `sale.completed` (la que emite `ops` y lee la proyección).
/// `sale` es el objeto de cabecera de la venta; `items` y `payments` van como objetos JSON.
/// Las formas planas de versiones anteriores las lleva el upcaster (`events/upcast.rs`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaleCompletedPayload {
    pub sale: serde_json::Value,
    #[serde(default)]
    pub items: Vec<serde_json::Value>,
    #[serde(default)]
    pub payments: Vec<serde_json::Value>,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaleCancelledPayload {
    pub sale_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cancel_id: Option<String>,
    pub reason: String,
    #[serde(default = "default_true")]
    pub restored_stock: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaleRefundLinePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sale_item_id: Option<String>,
    pub product_id: Option<String>,
    pub qty_milli: Milli,
    pub amount_cents: Cents,
    pub restocked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaleRefundedPayload {
    pub sale_id: String,
    pub refund_id: String,
    pub amount_cents: Cents,
    pub lines: Vec<SaleRefundLinePayload>,
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit_cents: Option<Cents>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cash_cents: Option<Cents>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason_code: Option<String>,
}
