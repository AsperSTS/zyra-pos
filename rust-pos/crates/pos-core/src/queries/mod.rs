//! Consultas de lectura para la UI e informes.
//!
//! Todas las funciones en este módulo son de solo lectura (sin mutaciones ni eventos).

pub mod analysis;
pub mod cash;
pub mod cash_session;
pub mod catalog;
pub mod credits;
pub mod customers;
pub mod dashboard;
mod dashboard_parts;
pub mod devices;
pub mod expenses;
pub mod insights;
mod insights_more;
pub mod loans;
pub mod orders;
pub mod promotions;
pub mod reports;
pub mod returns;
pub mod revert;
pub mod sales;
pub mod seasons;
pub mod settings;
pub mod stock;
pub mod units;
pub mod users;

pub use analysis::{
    finance_analysis, forecast_analysis, products_analysis, sales_analysis, stock_analysis,
    FinanceAnalysis, ForecastAnalysis, ProductsAnalysis, SalesAnalysis, StockAnalysis,
};
pub use cash::{cash_status, combined_cash_status, list_cash_closes};
pub use catalog::{
    find_product, get_product, inventory_summary, list_code_conflicts, list_products,
    list_products_cursor, list_products_filtered, matches_by_code, StockFilter,
};
pub use credits::{credit_detail, credit_totals, list_credits};
pub use customers::{credit_aging, customer_statement, list_customers};
pub use dashboard::{dashboard, window_for, DashboardData, Period, PeriodWindow};
pub use devices::{device_label, is_device_revoked, list_quarantine, QuarantineRow};
pub use expenses::{list_expenses, month_summary, totals_by_category};
pub use insights::{all_insights, Insight};
pub use loans::{list_loans, loan_detail, loan_status, loan_totals};
pub use orders::{get_order, list_orders, list_orders_due_today};
pub use promotions::{evaluate_line_promotions, get_customer_special_price, list_promotions};
pub use reports::{bootstrap, export_sales_csv, report, sales_months};
pub use returns::{list_refunds, sale_for_return};
pub use revert::{
    preview_revert, state_at, RevertChange, RevertFilter, RevertPlan, SnapshotProduct,
};
pub use sales::{get_sale, list_sales, list_sales_cursor};
pub use seasons::{profile as season_profile, MonthStat, SeasonProfile};
pub use settings::{get_all_settings, get_setting};
pub use stock::{
    get_available_stock, get_current_stock, get_effective_price, get_price_info,
    list_pending_price_schedules, list_price_changes, list_stock_moves, suggest_last_known_cost,
};
pub use units::{get_unit, list_units, UnitInfo};
pub use users::{
    active_admin_count, get_user_by_id, get_user_by_username, list_users, needs_initial_setup,
    UserRow,
};
