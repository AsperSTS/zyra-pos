//! Proyección del catálogo de clientes.

use rusqlite::{params, Connection};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::model::Event;

pub fn apply_customer_upsert(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let (id, name, phone, note, limit, has_credit, tax_id, tax_name, tax_zip, tax_regime) =
        if let Some(c) = p.get("customer") {
            (
                c.get("id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| Error::msg("falta customer.id"))?,
                c.get("name").and_then(Value::as_str).unwrap_or(""),
                c.get("phone").and_then(Value::as_str).unwrap_or(""),
                c.get("note").and_then(Value::as_str).unwrap_or(""),
                c.get("credit_limit_cents")
                    .and_then(Value::as_i64)
                    .unwrap_or(0),
                c.get("has_credit")
                    .and_then(Value::as_bool)
                    .unwrap_or(false) as i64,
                c.get("tax_id").and_then(Value::as_str),
                c.get("tax_name").and_then(Value::as_str),
                c.get("tax_zip").and_then(Value::as_str),
                c.get("tax_regime").and_then(Value::as_str),
            )
        } else {
            (
                p.get("customer_id")
                    .or_else(|| p.get("id"))
                    .and_then(Value::as_str)
                    .ok_or_else(|| Error::msg("falta customer_id"))?,
                p.get("name").and_then(Value::as_str).unwrap_or(""),
                p.get("phone").and_then(Value::as_str).unwrap_or(""),
                p.get("note").and_then(Value::as_str).unwrap_or(""),
                p.get("credit_limit_cents")
                    .and_then(Value::as_i64)
                    .unwrap_or(0),
                p.get("has_credit")
                    .and_then(Value::as_bool)
                    .unwrap_or(false) as i64,
                p.get("tax_id").and_then(Value::as_str),
                p.get("tax_name").and_then(Value::as_str),
                p.get("tax_zip").and_then(Value::as_str),
                p.get("tax_regime").and_then(Value::as_str),
            )
        };

    conn.execute(
        "INSERT INTO customers
            (id, name, phone, credit_limit_cents, has_credit, tax_id, tax_name, tax_zip, tax_regime, note, updated_hlc)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT(id) DO UPDATE SET
            name = excluded.name,
            phone = excluded.phone,
            credit_limit_cents = excluded.credit_limit_cents,
            has_credit = excluded.has_credit,
            tax_id = excluded.tax_id,
            tax_name = excluded.tax_name,
            tax_zip = excluded.tax_zip,
            tax_regime = excluded.tax_regime,
            note = excluded.note,
            updated_hlc = excluded.updated_hlc
         WHERE excluded.updated_hlc > customers.updated_hlc",
        params![id, name, phone, limit, has_credit, tax_id, tax_name, tax_zip, tax_regime, note, event.hlc],
    )?;
    Ok(())
}
