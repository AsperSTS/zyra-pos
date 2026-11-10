//! Modelos y DTOs transferidos entre el núcleo y la interfaz de usuario.
//!
//! Todos los tipos aquí derivan `TS` para generar automáticamente sus contratos TypeScript.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Barcode {
    pub barcode: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Product {
    pub id: String,
    pub barcode: String,
    pub internal_code: Option<String>,
    pub name: String,
    pub category: String,
    pub price_cents: i64,
    pub cost_cents: Option<i64>,
    pub unit: String,
    pub stock_min_milli: i64,
    pub stock_milli: i64,
    pub active: bool,
    pub barcodes: Vec<Barcode>,
    #[ts(optional)]
    pub has_pending_price: Option<bool>,
    #[ts(optional = nullable)]
    pub next_price_cents: Option<i64>,
    #[ts(optional = nullable)]
    pub next_price_at_stock_milli: Option<i64>,
    #[ts(optional)]
    pub reserved_milli: Option<i64>,
    #[ts(optional)]
    pub available_milli: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Customer {
    pub id: String,
    pub name: String,
    pub phone: String,
    pub note: String,
    pub balance_cents: i64,
    pub last_sale: Option<i64>,
    #[ts(optional)]
    pub tax_id: Option<String>,
    #[ts(optional)]
    pub tax_name: Option<String>,
    #[ts(optional)]
    pub tax_zip: Option<String>,
    #[ts(optional)]
    pub tax_regime: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SaleItem {
    pub id: String,
    pub product_id: Option<String>,
    pub code: String,
    pub name: String,
    pub qty_milli: i64,
    pub unit_price_cents: i64,
    pub unit_cost_cents: Option<i64>,
    pub discount_cents: i64,
    pub subtotal_cents: i64,
    #[serde(default)]
    #[ts(optional)]
    pub promo_id: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub promo_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SaleSummary {
    pub id: String,
    pub folio: String,
    pub device_id: String,
    pub created_at: i64,
    pub subtotal_cents: i64,
    pub discount_cents: i64,
    pub total_cents: i64,
    pub paid_cents: i64,
    pub change_cents: i64,
    pub payment_method: String,
    pub customer_id: Option<String>,
    #[ts(type = "'cerrada' | 'cancelada'")]
    pub status: String,
    pub note: String,
    pub cancel_reason: String,
    pub items: i64,
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SaleDetail {
    pub id: String,
    pub folio: String,
    pub device_id: String,
    pub created_at: i64,
    pub subtotal_cents: i64,
    pub discount_cents: i64,
    pub total_cents: i64,
    pub paid_cents: i64,
    pub change_cents: i64,
    pub payment_method: String,
    pub customer_id: Option<String>,
    #[ts(type = "'cerrada' | 'cancelada'")]
    pub status: String,
    pub note: String,
    pub cancel_reason: String,
    pub items: Vec<SaleItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CashMove {
    pub id: String,
    #[ts(type = "'in' | 'out'")]
    pub kind: String,
    pub amount_cents: i64,
    pub reason: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CashSession {
    pub id: String,
    pub opened_at: i64,
    pub opening_cents: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LastCashClose {
    pub id: String,
    pub opened_at: i64,
    pub closed_at: Option<i64>,
    pub opening_cents: i64,
    pub counted_cents: Option<i64>,
    pub expected_cents: Option<i64>,
    pub difference_cents: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(untagged)]
pub enum CashStatus {
    Closed {
        #[ts(type = "false")]
        open: bool,
        last: Option<LastCashClose>,
    },
    Open {
        #[ts(type = "true")]
        open: bool,
        session: CashSession,
        cash_sales_cents: i64,
        moves_in_cents: i64,
        moves_out_cents: i64,
        expected_cents: i64,
        sales_count: i64,
        moves: Vec<CashMove>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Peer {
    pub device_id: String,
    pub name: String,
    pub address: String,
    pub last_seen: Option<i64>,
    pub last_result: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub short_code: String,
    pub events: i64,
    pub data_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SyncInfo {
    pub port: u16,
    pub ip: String,
    pub peers: Vec<Peer>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Bootstrap {
    pub business_name: String,
    pub receipt_footer: String,
    pub products: Vec<Product>,
    pub customers: Vec<Customer>,
    pub cash: CashStatus,
    pub recent_sales: Vec<SaleSummary>,
    pub device: Device,
    pub sync: SyncInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SyncStatus {
    pub device: Device,
    pub port: u16,
    pub ip: String,
    pub token: String,
    pub peers: Vec<Peer>,
    pub heads: Vec<crate::model::Head>,
    #[ts(optional)]
    pub conflicts: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TopProduct {
    pub product_id: Option<String>,
    pub name: String,
    pub qty_milli: i64,
    pub total_cents: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PaymentMethodSummary {
    pub method: String,
    pub count: i64,
    pub total_cents: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DaySummary {
    pub day: String,
    pub count: i64,
    pub total_cents: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Report {
    pub tickets: i64,
    pub total_cents: i64,
    pub discount_cents: i64,
    pub paid_cents: i64,
    pub profit_cents: i64,
    pub expenses_cents: i64,
    pub net_cents: i64,
    pub average_ticket_cents: i64,
    pub top_products: Vec<TopProduct>,
    pub by_method: Vec<PaymentMethodSummary>,
    pub by_day: Vec<DaySummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CartLine {
    pub key: String,
    pub product: Product,
    pub qty_milli: i64,
    pub discount_cents: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SaleResult {
    pub id: String,
    pub folio: String,
    pub total_cents: i64,
    pub paid_cents: i64,
    pub change_cents: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SyncResult {
    pub peer: String,
    pub name: String,
    pub received: i64,
    pub sent: i64,
    pub summary: String,
}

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

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AuthUser {
    pub id: String,
    pub name: String,
    pub username: String,
    pub role: String,
    /// Permisos del rol (`Permission::as_str`). La UI solo los usa para mostrar u ocultar pantallas;
    /// el backend vuelve a validar cada acción.
    pub permissions: Vec<String>,
}

impl AuthUser {
    /// Arma el usuario con los permisos que corresponden a su rol.
    pub fn new(id: String, name: String, username: String, role: String) -> Self {
        // Un rol desconocido se trata como cajero: el de menos permisos.
        let parsed = role
            .parse::<crate::auth::Role>()
            .unwrap_or(crate::auth::Role::Cashier);
        let permissions = crate::auth::permissions(parsed)
            .iter()
            .map(|p| p.as_str().to_string())
            .collect();
        Self {
            id,
            name,
            username,
            role,
            permissions,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct SetupBusinessInput {
    pub business_name: String,
    pub owner_name: String,
    pub owner_username: Option<String>,
    pub pin: String,
    pub require_open_register: Option<bool>,
    pub seed_demo_data: Option<bool>,
}

pub mod orders;
pub mod promotions;
pub use orders::*;
pub use promotions::*;
