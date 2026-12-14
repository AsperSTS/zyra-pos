//! Operaciones de negocio agrupadas por dominio.
//!
//! Toda operación recibe `&Actor` como primer parámetro (o crea la sesión en `login`),
//! verifica los permisos en el núcleo (R48), y emite eventos inmutables que llevan `actor_id` (R49).

pub mod cart;
pub mod cash;
pub mod catalog;
pub mod credits;
pub mod devices;
pub mod expenses;
pub mod loans;
pub mod orders;
pub mod promotions;
pub mod returns;
pub mod revert;
pub mod sale_cancel;
pub mod sales;
pub mod settings;
pub mod stock;
pub mod units;
pub mod users;

pub use cart::{
    get_pending_cart, quote_cart, save_pending_cart, QuoteCartInput, QuoteDiscountInput,
    QuoteItemInput,
};
pub use cash::{add_cash_move, add_expense, close_cash, open_cash, open_session};
pub use catalog::{
    add_barcode, add_stock, remove_barcode, resolve_code_conflict, upsert_product, BarcodeInput,
    ProductInput,
};
pub use credits::{
    add_credit_payment, create_fixed_credit, create_flexible_credit, create_loan_credit,
    mark_credit_paid, today_iso_from_ms, CreditPaymentInput, FixedCreditInput, FlexibleCreditInput,
    LoanCreditInput, FREQ_BIWEEKLY, FREQ_MONTHLY, FREQ_WEEKLY, TERM_FIXED, TERM_FLEXIBLE,
    TERM_LOAN,
};
pub use devices::{resolve_quarantine, revoke_device};
pub use expenses::{
    add_expense as record_expense, delete_expense, ExpenseInput, EXPENSE_CATEGORIES,
};
#[allow(deprecated)]
pub use loans::{add_loan_payment, add_payment, grant_loan, upsert_customer, CustomerInput};
pub use orders::{add_deposit, cancel_order, create_order, deliver_order, mark_ready};
pub use promotions::{create_promotion, delete_promotion, end_promotion, set_customer_price};
pub use returns::{
    calculate_line_refund, register_refund, RefundItemInput, RegisterRefundInput,
    REFUND_REASON_BILLING_ERROR, REFUND_REASON_DAMAGED, REFUND_REASON_EXCHANGE,
    REFUND_REASON_OTHER, REFUND_REASON_REGRET,
};
pub use revert::{preview_revert_changes, revert_changes, RevertInput};
pub use sales::{
    cancel_sale, create_sale, PaymentPartInput, SaleInput, SaleItemInput, PAYMENT_CARD,
    PAYMENT_CASH, PAYMENT_CREDIT, PAYMENT_DEPOSIT, PAYMENT_TRANSFER,
};
pub use settings::{
    setup_business, update_setting, update_settings, InitialSetupInput, KEY_BLIND_CASH_COUNT,
    KEY_BUSINESS_NAME, KEY_CURRENCY_SYMBOL, KEY_LOW_STOCK_DEFAULT, KEY_RECEIPT_FOOTER,
    KEY_REQUIRE_OPEN_REGISTER, KEY_SEED_DEMO_DATA, KEY_SESSION_TIMEOUT_MINUTES,
};
pub use stock::{
    adjust_stock, cancel_pending_price, change_price, loss_stock, receive_stock, AdjustStockInput,
    LossStockInput, ReceiveStockInput,
};
pub use units::{create_unit, CreateUnitInput};
pub use users::{
    change_pin, create_user, login, login_with_sensor, set_user_active, setup_initial_owner,
    step_up,
};
