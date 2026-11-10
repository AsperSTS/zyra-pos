//! Pedidos y encargos (D).

use serde::{Deserialize, Serialize};

use crate::money::{Cents, Milli};

// ==========================================
// 11. Pedidos y Encargos (D)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderItemPayload {
    pub item_id: String,
    pub product_id: Option<String>,
    pub name: String,
    pub qty: Milli,
    pub unit_price: Cents,
    pub subtotal: Cents,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderCreatedPayload {
    pub order_id: String,
    pub kind: String, // "layaway" o "special_order"
    pub customer_id: String,
    pub total_cents: Cents,
    pub deposit_cents: Cents,
    pub due_date: Option<i64>,
    pub items: Vec<OrderItemPayload>,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderDepositAddedPayload {
    pub order_id: String,
    pub deposit_id: String,
    pub amount_cents: Cents,
    pub method: String,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderReadyPayload {
    pub order_id: String,
    pub ready_at: i64,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderDeliveredPayload {
    pub order_id: String,
    pub delivered_at: i64,
    pub sale_id: Option<String>,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderCancelledPayload {
    pub order_id: String,
    pub cancelled_at: i64,
    pub reason: String,
    pub refund_amount_cents: Cents,
}
