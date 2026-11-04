//! Consultas de lectura para la UI e informes.
//!
//! Todas las funciones en este módulo son de solo lectura (sin mutaciones ni eventos).

pub mod cash;
pub mod catalog;
pub mod customers;
pub mod loans;
pub mod reports;
pub mod sales;
pub mod users;

pub use cash::cash_status;
pub use catalog::{find_product, get_product, list_code_conflicts, list_products, matches_by_code};
pub use customers::list_customers;
pub use loans::{list_loans, loan_detail, loan_status, loan_totals};
pub use reports::{bootstrap, report};
pub use sales::{get_sale, list_sales};
pub use users::{
    active_admin_count, get_user_by_id, get_user_by_username, list_users, needs_initial_setup,
    UserRow,
};
