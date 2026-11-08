//! Claves de la tabla `settings`. Módulo neutral: lo usan `ops` (escribe) y `queries` (lee)
//! sin que una capa dependa de la otra.

pub const KEY_BUSINESS_NAME: &str = "business_name";
pub const KEY_RECEIPT_FOOTER: &str = "receipt_footer";
pub const KEY_CURRENCY_SYMBOL: &str = "currency_symbol";
pub const KEY_REQUIRE_OPEN_REGISTER: &str = "require_open_register";
pub const KEY_BLIND_CASH_COUNT: &str = "blind_cash_count";
pub const KEY_SEED_DEMO_DATA: &str = "seed_demo_data";
pub const KEY_LOW_STOCK_DEFAULT: &str = "low_stock_default";
pub const KEY_SESSION_TIMEOUT_MINUTES: &str = "session_timeout_minutes";
