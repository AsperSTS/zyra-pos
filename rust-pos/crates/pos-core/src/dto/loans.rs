//! Préstamos y su estado.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum LoanStatus {
    #[serde(rename = "vigente")]
    Vigente,
    #[serde(rename = "vencido")]
    Vencido,
    #[serde(rename = "liquidado")]
    Liquidado,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LoanPaymentItem {
    pub id: String,
    pub amount_cents: i64,
    pub method: String,
    pub note: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Loan {
    pub id: String,
    pub customer_id: String,
    pub customer_name: String,
    pub amount_cents: i64,
    pub paid_cents: i64,
    pub balance_cents: i64,
    pub progress_pct: f64,
    pub due_at: Option<i64>,
    pub note: String,
    pub created_at: i64,
    pub from_cash: bool,
    pub status: LoanStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LoanDetail {
    pub id: String,
    pub customer_id: String,
    pub customer_name: String,
    pub amount_cents: i64,
    pub paid_cents: i64,
    pub balance_cents: i64,
    pub progress_pct: f64,
    pub due_at: Option<i64>,
    pub note: String,
    pub created_at: i64,
    pub from_cash: bool,
    pub status: LoanStatus,
    pub payments: Vec<LoanPaymentItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LoanTotals {
    pub outstanding_cents: i64,
    pub active: i64,
    pub overdue: i64,
}
