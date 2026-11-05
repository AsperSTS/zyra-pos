//! Consultas de ajustes y configuración del negocio (T2.11).

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::error::Result;
use crate::ops::settings::{
    KEY_BLIND_CASH_COUNT, KEY_BUSINESS_NAME, KEY_CURRENCY_SYMBOL, KEY_LOW_STOCK_DEFAULT,
    KEY_RECEIPT_FOOTER, KEY_REQUIRE_OPEN_REGISTER, KEY_SEED_DEMO_DATA, KEY_SESSION_TIMEOUT_MINUTES,
};

pub fn get_setting(conn: &Connection, key: &str) -> Result<Option<String>> {
    let val: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()?;
    Ok(val)
}

pub fn get_all_settings(conn: &Connection) -> Result<Value> {
    let mut stmt = conn.prepare("SELECT key, value FROM settings")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;

    let mut map = std::collections::HashMap::new();
    for r in rows {
        let (k, v) = r?;
        map.insert(k, v);
    }

    let business_name = map
        .get(KEY_BUSINESS_NAME)
        .cloned()
        .unwrap_or_else(|| "Mi Negocio".to_string());
    let receipt_footer = map
        .get(KEY_RECEIPT_FOOTER)
        .cloned()
        .unwrap_or_else(|| "¡Gracias por su compra!".to_string());
    let currency_symbol = map
        .get(KEY_CURRENCY_SYMBOL)
        .cloned()
        .unwrap_or_else(|| "$".to_string());
    let require_open_register = map
        .get(KEY_REQUIRE_OPEN_REGISTER)
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false);
    let blind_cash_count = map
        .get(KEY_BLIND_CASH_COUNT)
        .map(|v| v != "false" && v != "0")
        .unwrap_or(true);
    let seed_demo_data = map
        .get(KEY_SEED_DEMO_DATA)
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false);
    let low_stock_default = map
        .get(KEY_LOW_STOCK_DEFAULT)
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(5);
    let session_timeout_minutes = map
        .get(KEY_SESSION_TIMEOUT_MINUTES)
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);

    Ok(json!({
        "businessName": business_name,
        "receiptFooter": receipt_footer,
        "currencySymbol": currency_symbol,
        "requireOpenRegister": require_open_register,
        "blindCashCount": blind_cash_count,
        "seedDemoData": seed_demo_data,
        "lowStockDefault": low_stock_default,
        "sessionTimeoutMinutes": session_timeout_minutes,
    }))
}
