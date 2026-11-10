//! Proyección de ventas, cancelaciones y devoluciones.
//!
//! # Alternativa de reversa de stock elegida (B1, B2, B18)
//! - Al aplicar `sale.completed`: se registra la venta y sus partidas. Para cada
//!   partida se inserta su movimiento negativo en `stock_moves`. Luego se verifica
//!   si ya existe un registro en `sale_cancellations` para este `sale_id`. Si ya existe
//!   y `restored_stock != 0`, se inserta de inmediato el movimiento de reversa
//!   positivo correspondiente.
//! - Al aplicar `sale.cancelled`: se inserta en `sale_cancellations` con
//!   `INSERT OR IGNORE` (sin `UPDATE sales`). Luego se consulta `sale_items`: si la venta
//!   ya había sido aplicada previamente y `restored_stock != 0`, se insertan los
//!   movimientos de reversa positivos en `stock_moves`.
//! - Ambas ramas generan movimientos con id canónico `{cancel_id}:rev:{item_id}` y
//!   usan `INSERT OR IGNORE`. El resultado final en `stock_moves` y `sales` es
//!   estrictamente conmutativo e idéntico sin importar el orden de llegada.

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::model::Event;

struct SaleHeader {
    sale_id: String,
    folio: String,
    sale_num: i64,
    session_id: Option<String>,
    cust_id: Option<String>,
    order_id: Option<String>,
    subtotal: i64,
    disc: i64,
    total: i64,
    paid: i64,
    change: i64,
    method: String,
    note: String,
}

fn str_or<'a>(v: &'a Value, key: &str, def: &'a str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or(def)
}

fn i64_or(v: &Value, key: &str, def: i64) -> i64 {
    v.get(key).and_then(Value::as_i64).unwrap_or(def)
}

fn opt_str(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_string)
}

pub fn apply_sale_completed(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let h = extract_sale_header(p)?;

    conn.execute(
        "INSERT OR IGNORE INTO sales
            (id, folio, sale_number, device_id, cash_session_id, customer_id,
             order_id, created_at, subtotal_cents, discount_cents, total_cents,
             paid_cents, change_cents, payment_method, status, note, cancel_reason)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 'cerrada', ?15, '')",
        params![
            h.sale_id,
            h.folio,
            h.sale_num,
            event.device_id,
            h.session_id,
            h.cust_id,
            h.order_id,
            event.created_at,
            h.subtotal,
            h.disc,
            h.total,
            h.paid,
            h.change,
            h.method,
            h.note,
        ],
    )?;

    insert_sale_items_and_stock(conn, event, &h.sale_id)?;
    insert_sale_payments(conn, p, &h.sale_id)?;
    check_and_apply_existing_cancellation(conn, &h.sale_id)?;
    Ok(())
}

fn extract_sale_header(p: &Value) -> Result<SaleHeader> {
    if let Some(s) = p.get("sale") {
        let sid = str_or(s, "id", "");
        if sid.is_empty() {
            return Err(Error::msg("falta sale.id"));
        }
        let total = i64_or(s, "total_cents", 0);
        let disc = i64_or(s, "discount_cents", 0);
        Ok(SaleHeader {
            sale_id: sid.to_string(),
            folio: str_or(s, "folio", "").to_string(),
            sale_num: i64_or(s, "sale_number", 0),
            session_id: opt_str(s, "cash_session_id").or_else(|| opt_str(p, "cash_session_id")),
            cust_id: opt_str(s, "customer_id"),
            order_id: opt_str(s, "order_id"),
            subtotal: i64_or(s, "subtotal_cents", total + disc),
            disc,
            total,
            paid: i64_or(s, "paid_cents", total),
            change: i64_or(s, "change_cents", 0),
            method: str_or(s, "payment_method", "efectivo").to_string(),
            note: str_or(s, "note", "").to_string(),
        })
    } else {
        let sid = str_or(p, "sale_id", "");
        if sid.is_empty() {
            return Err(Error::msg("falta sale_id"));
        }
        let total = i64_or(p, "total", 0);
        let disc = i64_or(p, "discount", 0);
        Ok(SaleHeader {
            sale_id: sid.to_string(),
            folio: str_or(p, "folio", "").to_string(),
            sale_num: i64_or(p, "sale_number", 0),
            session_id: opt_str(p, "cash_session_id"),
            cust_id: opt_str(p, "customer_id"),
            order_id: opt_str(p, "order_id"),
            subtotal: total + disc,
            disc,
            total,
            paid: i64_or(p, "cash_received", total),
            change: i64_or(p, "change", 0),
            method: "efectivo".to_string(),
            note: str_or(p, "note", "").to_string(),
        })
    }
}

/// Salida de inventario de un renglón vendido; su id (`evento:line:renglón`) hace idempotente el reintento.
fn insert_sale_stock_out(
    conn: &Connection,
    event: &Event,
    sale_id: &str,
    item_id: &str,
    product_id: &str,
    qty_milli: i64,
) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO stock_moves
            (id, product_id, delta_milli, reason, ref_id, note, created_at, device_id)
         VALUES (?1, ?2, ?3, 'venta', ?4, '', ?5, ?6)",
        params![
            format!("{}:line:{}", event.id, item_id),
            product_id,
            -qty_milli,
            sale_id,
            event.created_at,
            event.device_id
        ],
    )?;
    Ok(())
}

fn insert_sale_items_and_stock(conn: &Connection, event: &Event, sale_id: &str) -> Result<()> {
    let Some(items) = event.payload.get("items").and_then(Value::as_array) else {
        return Ok(());
    };

    for item in items {
        let item_id = str_or(item, "id", str_or(item, "item_id", ""));
        if item_id.is_empty() {
            continue;
        }
        let prod_id = item.get("product_id").and_then(Value::as_str);
        let qty = i64_or(item, "qty_milli", i64_or(item, "qty", 0));
        let list_price = i64_or(item, "list_price", 0);
        let unit_price = i64_or(item, "unit_price_cents", i64_or(item, "unit_price", 0));
        let unit_cost = item
            .get("unit_cost_cents")
            .or_else(|| item.get("unit_cost"))
            .and_then(Value::as_i64);
        let discount = i64_or(item, "discount_cents", i64_or(item, "discount", 0));
        let subtotal = i64_or(item, "subtotal_cents", i64_or(item, "subtotal", 0));
        let promo_id = item.get("promo_id").and_then(Value::as_str);

        conn.execute(
            "INSERT OR IGNORE INTO sale_items
                (id, sale_id, product_id, code, name, unit, qty_milli, list_price_cents,
                 unit_price_cents, unit_cost_cents, discount_cents, subtotal_cents, promo_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                item_id,
                sale_id,
                prod_id,
                str_or(item, "code", ""),
                str_or(item, "name", ""),
                str_or(item, "unit", "PIEZA"),
                qty,
                list_price,
                unit_price,
                unit_cost,
                discount,
                subtotal,
                promo_id,
            ],
        )?;

        if let Some(pid) = prod_id {
            insert_sale_stock_out(conn, event, sale_id, item_id, pid, qty)?;
        }
    }
    Ok(())
}

fn insert_sale_payments(conn: &Connection, p: &Value, sale_id: &str) -> Result<()> {
    if let Some(payments) = p.get("payments").and_then(Value::as_array) {
        if !payments.is_empty() {
            for (idx, pay) in payments.iter().enumerate() {
                let method = str_or(pay, "method", "efectivo");
                let amount = i64_or(pay, "amount", i64_or(pay, "amount_cents", 0));
                let reference = str_or(pay, "reference", "");
                conn.execute(
                    "INSERT OR IGNORE INTO sale_payments (id, sale_id, method, amount_cents, reference)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        format!("{}:pay:{}", sale_id, idx),
                        sale_id,
                        method,
                        amount,
                        reference
                    ],
                )?;
            }
            return Ok(());
        }
    }

    let s = p.get("sale").unwrap_or(p);
    let method = str_or(s, "payment_method", "efectivo");
    let amount = i64_or(
        s,
        "paid_cents",
        i64_or(s, "total_cents", i64_or(s, "total", 0)),
    );
    conn.execute(
        "INSERT OR IGNORE INTO sale_payments (id, sale_id, method, amount_cents, reference)
         VALUES (?1, ?2, ?3, ?4, '')",
        params![format!("{}:pay:0", sale_id), sale_id, method, amount],
    )?;
    Ok(())
}

fn check_and_apply_existing_cancellation(conn: &Connection, sale_id: &str) -> Result<()> {
    let cancel = conn.query_row(
        "SELECT cancel_id, restored_stock, created_at, device_id FROM sale_cancellations WHERE sale_id = ?1",
        params![sale_id],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? != 0, row.get::<_, i64>(2)?, row.get::<_, String>(3)?)),
    ).optional()?;

    let Some((cancel_id, restored_stock, created_at, dev_id)) = cancel else {
        return Ok(());
    };
    if !restored_stock {
        return Ok(());
    }

    insert_reversal_stock_moves(conn, sale_id, &cancel_id, created_at, &dev_id)
}

fn insert_reversal_stock_moves(
    conn: &Connection,
    sale_id: &str,
    cancel_id: &str,
    created_at: i64,
    dev_id: &str,
) -> Result<()> {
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
        if let Some(pid) = product_id {
            conn.execute(
                "INSERT OR IGNORE INTO stock_moves
                    (id, product_id, delta_milli, reason, ref_id, note, created_at, device_id)
                 VALUES (?1, ?2, ?3, 'cancelacion', ?4, '', ?5, ?6)",
                params![
                    format!("{}:rev:{}", cancel_id, item_id),
                    pid,
                    qty,
                    sale_id,
                    created_at,
                    dev_id
                ],
            )?;
        }
    }
    Ok(())
}

pub fn apply_sale_cancelled(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let sale_id = str_or(p, "sale_id", "");
    if sale_id.is_empty() {
        return Err(Error::msg("falta sale_id"));
    }
    let cancel_id = str_or(p, "cancel_id", &event.id);
    let reason = str_or(p, "reason", "");
    let restored_stock = p
        .get("restored_stock")
        .and_then(Value::as_bool)
        .unwrap_or(true);

    conn.execute(
        "INSERT OR IGNORE INTO sale_cancellations
            (sale_id, cancel_id, reason, restored_stock, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            sale_id,
            cancel_id,
            reason,
            restored_stock as i64,
            event.created_at,
            event.device_id
        ],
    )?;

    if restored_stock {
        insert_reversal_stock_moves(conn, sale_id, cancel_id, event.created_at, &event.device_id)?;
    }
    Ok(())
}

pub fn apply_sale_refunded(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    let refund_id = str_or(p, "refund_id", &event.id);
    let sale_id = str_or(p, "sale_id", "");
    if sale_id.is_empty() {
        return Err(Error::msg("falta sale_id"));
    }
    let amount = i64_or(p, "amount_cents", 0);
    let method = str_or(p, "method", "efectivo");
    let note = str_or(p, "note", "");

    conn.execute(
        "INSERT OR IGNORE INTO sale_refunds (refund_id, sale_id, amount_cents, method, note, created_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![refund_id, sale_id, amount, method, note, event.created_at, event.device_id],
    )?;

    if let Some(lines) = p.get("lines").and_then(Value::as_array) {
        for (idx, line) in lines.iter().enumerate() {
            let line_id = format!("{}:{}", refund_id, idx);
            let sale_item_id = line.get("sale_item_id").and_then(Value::as_str);
            let prod_id = line.get("product_id").and_then(Value::as_str);
            let qty = i64_or(line, "qty_milli", 0);
            let line_amt = i64_or(line, "amount_cents", 0);
            let restocked = line
                .get("restocked")
                .and_then(Value::as_bool)
                .unwrap_or(true);

            conn.execute(
                "INSERT OR IGNORE INTO sale_refund_lines (id, refund_id, sale_item_id, product_id, qty_milli, amount_cents, restocked)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![line_id, refund_id, sale_item_id, prod_id, qty, line_amt, restocked as i64],
            )?;

            if restocked {
                if let Some(pid) = prod_id {
                    conn.execute(
                        "INSERT OR IGNORE INTO stock_moves
                            (id, product_id, delta_milli, reason, ref_id, note, created_at, device_id)
                         VALUES (?1, ?2, ?3, 'devolucion', ?4, '', ?5, ?6)",
                        params![format!("{}:line:{}", refund_id, idx), pid, qty, sale_id, event.created_at, event.device_id],
                    )?;
                }
            }
        }
    }
    Ok(())
}
