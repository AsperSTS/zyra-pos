//! Proyecciones: cómo un evento se convierte en estado consultable.
//!
//! Reglas:
//! - Aplicar un evento es idempotente.
//! - Los eventos desconocidos se ignoran (compatibilidad hacia adelante).
//! - El stock nunca se escribe directo: se deriva de `stock_moves`.
//! - Precio y nombre usan LWW con el HLC del evento.

use rusqlite::{params, Connection};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::model::Event;

fn text(value: &Value, key: &str) -> Result<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| Error::msg(format!("falta el campo de texto '{key}'")))
}

fn number(value: &Value, key: &str) -> Result<i64> {
    value
        .get(key)
        .and_then(Value::as_i64)
        .ok_or_else(|| Error::msg(format!("falta el campo numérico '{key}'")))
}

fn optional_number(value: &Value, key: &str) -> Option<i64> {
    value.get(key).and_then(Value::as_i64)
}

fn optional_text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

pub fn apply(conn: &Connection, event: &Event) -> Result<()> {
    match event.kind.as_str() {
        "product.upsert" => apply_product(conn, event),
        "product.barcode.add" => apply_barcode(conn, event),
        "stock.received" | "stock.adjusted" | "stock.counted" => apply_stock(conn, event),
        "sale.completed" => apply_sale(conn, event),
        "sale.cancelled" => apply_cancel(conn, event),
        "customer.upsert" => apply_customer(conn, event),
        "payment.received" => apply_payment(conn, event),
        "cash.opened" => apply_cash_open(conn, event),
        "cash.closed" => apply_cash_close(conn, event),
        "cash.moved" => apply_cash_move(conn, event),
        "expense.recorded" => apply_expense(conn, event),
        "loan.granted" => apply_loan_granted(conn, event),
        "loan.payment" => apply_loan_payment(conn, event),
        // Un evento de una versión futura se conserva crudo y se ignora aquí.
        _ => Ok(()),
    }
}

fn apply_product(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload["product"];
    let id = text(p, "id")?;
    conn.execute(
        "INSERT INTO products
            (id, barcode, internal_code, name, search_name, category, price_cents,
             cost_cents, unit, stock_min_milli, active, updated_hlc)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
         ON CONFLICT(id) DO UPDATE SET
            barcode = excluded.barcode,
            internal_code = excluded.internal_code,
            name = excluded.name,
            search_name = excluded.search_name,
            category = excluded.category,
            price_cents = excluded.price_cents,
            cost_cents = excluded.cost_cents,
            unit = excluded.unit,
            stock_min_milli = excluded.stock_min_milli,
            active = excluded.active,
            updated_hlc = excluded.updated_hlc
         WHERE excluded.updated_hlc > products.updated_hlc",
        params![
            id,
            text(p, "barcode")?,
            optional_text(p, "internal_code"),
            text(p, "name")?,
            text(p, "search_name")?,
            p.get("category").and_then(Value::as_str).unwrap_or(""),
            number(p, "price_cents")?,
            optional_number(p, "cost_cents"),
            p.get("unit").and_then(Value::as_str).unwrap_or("PIEZA"),
            p.get("stock_min_milli")
                .and_then(Value::as_i64)
                .unwrap_or(5000),
            p.get("active").and_then(Value::as_bool).unwrap_or(true) as i64,
            event.hlc,
        ],
    )?;

    if let Some(barcodes) = event.payload.get("barcodes").and_then(Value::as_array) {
        for b in barcodes {
            let Some(code) = b.get("barcode").and_then(Value::as_str) else {
                continue;
            };
            if code.is_empty() {
                continue;
            }
            conn.execute(
                "INSERT OR IGNORE INTO product_barcodes (product_id, barcode, label)
                 VALUES (?1, ?2, ?3)",
                params![
                    id,
                    code,
                    b.get("label").and_then(Value::as_str).unwrap_or("")
                ],
            )?;
        }
    }
    Ok(())
}

fn apply_barcode(conn: &Connection, event: &Event) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO product_barcodes (product_id, barcode, label)
         VALUES (?1, ?2, ?3)",
        params![
            text(&event.payload, "product_id")?,
            text(&event.payload, "barcode")?,
            event
                .payload
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("")
        ],
    )?;
    Ok(())
}

fn apply_stock(conn: &Connection, event: &Event) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO stock_moves
            (id, product_id, delta_milli, reason, ref_id, note, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            event.id,
            text(&event.payload, "product_id")?,
            number(&event.payload, "delta_milli")?,
            text(&event.payload, "reason")?,
            optional_text(&event.payload, "ref_id"),
            event
                .payload
                .get("note")
                .and_then(Value::as_str)
                .unwrap_or(""),
            event.created_at,
            event.device_id,
        ],
    )?;
    Ok(())
}

fn apply_sale(conn: &Connection, event: &Event) -> Result<()> {
    let sale = &event.payload["sale"];
    let sale_id = text(sale, "id")?;

    conn.execute(
        "INSERT OR IGNORE INTO sales
            (id, folio, device_id, created_at, subtotal_cents, discount_cents,
             total_cents, paid_cents, change_cents, payment_method, customer_id,
             status, note, cancel_reason)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, '')",
        params![
            sale_id,
            text(sale, "folio")?,
            text(sale, "device_id")?,
            number(sale, "created_at")?,
            number(sale, "subtotal_cents")?,
            number(sale, "discount_cents")?,
            number(sale, "total_cents")?,
            number(sale, "paid_cents")?,
            number(sale, "change_cents")?,
            text(sale, "payment_method")?,
            optional_text(sale, "customer_id"),
            sale.get("status")
                .and_then(Value::as_str)
                .unwrap_or("cerrada"),
            sale.get("note").and_then(Value::as_str).unwrap_or(""),
        ],
    )?;

    let Some(items) = event.payload.get("items").and_then(Value::as_array) else {
        return Ok(());
    };

    for item in items {
        let item_id = text(item, "id")?;
        conn.execute(
            "INSERT OR IGNORE INTO sale_items
                (id, sale_id, product_id, code, name, qty_milli, unit_price_cents,
                 unit_cost_cents, discount_cents, subtotal_cents)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                item_id,
                sale_id,
                optional_text(item, "product_id"),
                item.get("code").and_then(Value::as_str).unwrap_or(""),
                text(item, "name")?,
                number(item, "qty_milli")?,
                number(item, "unit_price_cents")?,
                optional_number(item, "unit_cost_cents"),
                item.get("discount_cents")
                    .and_then(Value::as_i64)
                    .unwrap_or(0),
                number(item, "subtotal_cents")?,
            ],
        )?;

        // El stock sale del inventario como un movimiento más. Nunca se resta
        // directo a una columna: así dos ventas simultáneas no se pisan.
        if let Some(product_id) = item.get("product_id").and_then(Value::as_str) {
            conn.execute(
                "INSERT OR IGNORE INTO stock_moves
                    (id, product_id, delta_milli, reason, ref_id, note, created_at, device_id)
                 VALUES (?1, ?2, ?3, 'venta', ?4, '', ?5, ?6)",
                params![
                    format!("{}:line:{}", event.id, item_id),
                    product_id,
                    -number(item, "qty_milli")?,
                    sale_id,
                    event.created_at,
                    event.device_id,
                ],
            )?;
        }
    }
    Ok(())
}

fn apply_cancel(conn: &Connection, event: &Event) -> Result<()> {
    let sale_id = text(&event.payload, "sale_id")?;
    let reason = event
        .payload
        .get("reason")
        .and_then(Value::as_str)
        .unwrap_or("");

    conn.execute(
        "UPDATE sales SET status = 'cancelada', cancel_reason = ?2 WHERE id = ?1",
        params![sale_id, reason],
    )?;

    // Devolver la mercancía al stock, también como movimientos.
    let mut stmt =
        conn.prepare("SELECT id, product_id, qty_milli FROM sale_items WHERE sale_id = ?1")?;
    let rows = stmt.query_map(params![sale_id], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })?;
    let items = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    drop(stmt);

    for (item_id, product_id, qty) in items {
        if let Some(product_id) = product_id {
            conn.execute(
                "INSERT OR IGNORE INTO stock_moves
                    (id, product_id, delta_milli, reason, ref_id, note, created_at, device_id)
                 VALUES (?1, ?2, ?3, 'cancelacion', ?4, '', ?5, ?6)",
                params![
                    format!("{}:rev:{}", event.id, item_id),
                    product_id,
                    qty,
                    sale_id,
                    event.created_at,
                    event.device_id,
                ],
            )?;
        }
    }
    Ok(())
}

fn apply_customer(conn: &Connection, event: &Event) -> Result<()> {
    let c = &event.payload["customer"];
    conn.execute(
        "INSERT INTO customers (id, name, phone, note, updated_hlc)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(id) DO UPDATE SET
            name = excluded.name,
            phone = excluded.phone,
            note = excluded.note,
            updated_hlc = excluded.updated_hlc
         WHERE excluded.updated_hlc > customers.updated_hlc",
        params![
            text(c, "id")?,
            text(c, "name")?,
            c.get("phone").and_then(Value::as_str).unwrap_or(""),
            c.get("note").and_then(Value::as_str).unwrap_or(""),
            event.hlc,
        ],
    )?;
    Ok(())
}

fn apply_payment(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    conn.execute(
        "INSERT OR IGNORE INTO payments
            (id, customer_id, sale_id, amount_cents, method, note, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            text(p, "id")?,
            text(p, "customer_id")?,
            optional_text(p, "sale_id"),
            number(p, "amount_cents")?,
            p.get("method")
                .and_then(Value::as_str)
                .unwrap_or("efectivo"),
            p.get("note").and_then(Value::as_str).unwrap_or(""),
            number(p, "created_at")?,
            text(p, "device_id")?,
        ],
    )?;
    Ok(())
}

fn apply_cash_open(conn: &Connection, event: &Event) -> Result<()> {
    let s = &event.payload["session"];
    conn.execute(
        "INSERT OR IGNORE INTO cash_sessions
            (id, device_id, opened_at, opening_cents, note)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            text(s, "id")?,
            text(s, "device_id")?,
            number(s, "opened_at")?,
            number(s, "opening_cents")?,
            s.get("note").and_then(Value::as_str).unwrap_or(""),
        ],
    )?;
    Ok(())
}

fn apply_cash_close(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    conn.execute(
        "UPDATE cash_sessions SET
            closed_at = ?2, counted_cents = ?3, expected_cents = ?4,
            difference_cents = ?5, note = ?6
         WHERE id = ?1",
        params![
            text(p, "session_id")?,
            number(p, "closed_at")?,
            number(p, "counted_cents")?,
            number(p, "expected_cents")?,
            number(p, "difference_cents")?,
            p.get("note").and_then(Value::as_str).unwrap_or(""),
        ],
    )?;
    Ok(())
}

fn apply_cash_move(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    conn.execute(
        "INSERT OR IGNORE INTO cash_moves
            (id, session_id, kind, amount_cents, reason, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            text(p, "id")?,
            text(p, "session_id")?,
            text(p, "kind")?,
            number(p, "amount_cents")?,
            text(p, "reason")?,
            number(p, "created_at")?,
            text(p, "device_id")?,
        ],
    )?;
    Ok(())
}

fn apply_expense(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    conn.execute(
        "INSERT OR IGNORE INTO expenses
            (id, category, amount_cents, note, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            text(p, "id")?,
            text(p, "category")?,
            number(p, "amount_cents")?,
            p.get("note").and_then(Value::as_str).unwrap_or(""),
            number(p, "created_at")?,
            text(p, "device_id")?,
        ],
    )?;
    Ok(())
}

fn apply_loan_granted(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    conn.execute(
        "INSERT OR IGNORE INTO loans
            (id, customer_id, amount_cents, due_at, note, created_at, device_id, from_cash)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            text(p, "id")?,
            text(p, "customer_id")?,
            number(p, "amount_cents")?,
            p.get("due_at").and_then(Value::as_i64),
            p.get("note").and_then(Value::as_str).unwrap_or(""),
            number(p, "created_at")?,
            text(p, "device_id")?,
            p.get("from_cash").and_then(Value::as_bool).unwrap_or(false) as i64,
        ],
    )?;
    Ok(())
}

fn apply_loan_payment(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    conn.execute(
        "INSERT OR IGNORE INTO loan_payments
            (id, loan_id, amount_cents, method, note, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            text(p, "id")?,
            text(p, "loan_id")?,
            number(p, "amount_cents")?,
            p.get("method")
                .and_then(Value::as_str)
                .unwrap_or("efectivo"),
            p.get("note").and_then(Value::as_str).unwrap_or(""),
            number(p, "created_at")?,
            text(p, "device_id")?,
        ],
    )?;
    Ok(())
}
