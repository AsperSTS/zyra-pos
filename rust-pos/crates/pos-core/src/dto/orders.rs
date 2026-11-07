//! DTOs para pedidos y apartados (R68–R70).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OrderItem {
    pub id: String,
    pub order_id: String,
    #[ts(optional = nullable)]
    pub product_id: Option<String>,
    pub name: String,
    pub qty_milli: i64,
    pub unit_price_cents: i64,
    pub subtotal_cents: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OrderDeposit {
    pub id: String,
    pub order_id: String,
    pub amount_cents: i64,
    pub method: String,
    pub note: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OrderDetail {
    pub id: String,
    pub kind: String,
    pub customer_id: String,
    pub customer_name: String,
    pub customer_phone: String,
    pub status: String,
    pub total_cents: i64,
    pub deposit_cents: i64,
    pub balance_cents: i64,
    #[ts(optional = nullable)]
    pub due_date: Option<i64>,
    pub note: String,
    pub created_at: i64,
    #[ts(optional = nullable)]
    pub ready_at: Option<i64>,
    #[ts(optional = nullable)]
    pub delivered_at: Option<i64>,
    #[ts(optional = nullable)]
    pub cancelled_at: Option<i64>,
    #[ts(optional = nullable)]
    pub cancel_reason: Option<String>,
    #[ts(optional = nullable)]
    pub sale_id: Option<String>,
    pub items: Vec<OrderItem>,
    pub deposits: Vec<OrderDeposit>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct OrderItemInput {
    pub product_id: Option<String>,
    pub name: String,
    pub qty_milli: i64,
    pub unit_price_cents: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct OrderPaymentPartInput {
    pub method: String,
    pub amount_cents: i64,
    pub reference: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct CreateOrderInput {
    pub kind: String,
    pub customer_id: String,
    pub items: Vec<OrderItemInput>,
    pub deposit_cents: i64,
    pub deposit_method: Option<String>,
    pub due_date: Option<i64>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct AddDepositInput {
    pub order_id: String,
    pub amount_cents: i64,
    pub method: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct DeliverOrderInput {
    pub order_id: String,
    pub payment_method: String,
    pub payments: Option<Vec<OrderPaymentPartInput>>,
    pub paid_cents: Option<i64>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct CancelOrderInput {
    pub order_id: String,
    pub refund_cash: bool,
    pub reason: String,
}
