//! Clientes, préstamos y créditos (P).

use serde::{Deserialize, Serialize};

use crate::money::Cents;

// ==========================================
// 7. Clientes y Crédito (P)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomerUpsertedPayload {
    pub customer_id: String,
    pub name: String,
    pub phone: Option<String>,
    pub credit_limit_cents: Cents,
    pub has_credit: bool,
    pub tax_id: Option<String>,
    pub tax_name: Option<String>,
    pub tax_zip: Option<String>,
    pub tax_regime: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaymentReceivedPayload {
    pub id: String,
    pub customer_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sale_id: Option<String>,
    pub amount_cents: Cents,
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cash_session_id: Option<String>,
    pub note: String,
    pub created_at: i64,
    pub device_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoanGrantedPayload {
    pub id: String,
    pub customer_id: String,
    pub amount_cents: Cents,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_at: Option<i64>,
    pub note: String,
    pub from_cash: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cash_session_id: Option<String>,
    pub created_at: i64,
    pub device_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoanPaymentPayload {
    pub id: String,
    pub loan_id: String,
    pub amount_cents: Cents,
    pub method: String,
    pub note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cash_session_id: Option<String>,
    pub created_at: i64,
    pub device_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreditOpenedPayload {
    pub credit_id: String,
    pub customer_id: String,
    pub sale_id: Option<String>,
    /// `flexible`, `plazos` o `prestamo` (R41–R46).
    pub term_type: String,
    pub principal_cents: Cents,
    pub down_payment_cents: Cents,
    pub installments_count: u32,
    pub frequency: String,
    pub item_description: String,
    pub notes: String,
    pub installments: Vec<CreditInstallmentPayload>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreditInstallmentPayload {
    pub installment_num: i64,
    pub due_date: i64,
    pub amount_cents: Cents,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreditPaymentPayload {
    pub payment_id: String,
    pub credit_id: String,
    pub customer_id: String,
    pub amount_cents: Cents,
    pub cash_session_id: Option<String>,
    pub method: String,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreditAdjustedPayload {
    pub adjustment_id: String,
    pub credit_id: String,
    pub customer_id: String,
    pub delta_cents: Cents,
    pub reason: String,
}
