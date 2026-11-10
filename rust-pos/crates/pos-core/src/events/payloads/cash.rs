//! Caja y gastos (P).

use serde::{Deserialize, Serialize};

use crate::money::Cents;

// ==========================================
// 8. Caja y Gastos (P)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CashOpenedPayload {
    pub session_id: String,
    pub cashier_id: String,
    pub initial_cents: Cents,
    pub opened_at: i64,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CashClosedPayload {
    pub session_id: String,
    pub closed_by: String,
    pub closed_at: i64,
    /// `None` = cierre sin conteo (R38).
    pub declared_cents: Option<Cents>,
    pub expected_cents: Cents,
    pub difference_cents: Cents,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CashMovedPayload {
    pub move_id: String,
    pub session_id: String,
    pub kind: String, // "in", "out", "drop"
    pub amount_cents: Cents,
    pub reason: String,
    pub authorized_by: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpenseRecordedPayload {
    pub expense_id: String,
    pub session_id: Option<String>,
    pub category: String,
    pub amount_cents: Cents,
    pub description: String,
    pub recipient: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpenseVoidedPayload {
    pub expense_id: String,
    pub reason: String,
    pub voided_by: String,
    /// Rastro de auditoría: lo que se anuló, tal como estaba.
    pub description: String,
    pub amount_cents: Cents,
    pub category: String,
}
