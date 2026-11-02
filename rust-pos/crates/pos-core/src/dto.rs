//! Consultas de lectura para la UI. Nada de reglas de negocio aquí.

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::{json, Value};

use crate::error::Result;
use crate::normalize;

fn product_row(row: &Row<'_>) -> rusqlite::Result<Value> {
    let barcodes: String = row.get(11)?;
    Ok(json!({
        "id": row.get::<_, String>(0)?,
        "barcode": row.get::<_, String>(1)?,
        "internal_code": row.get::<_, Option<String>>(2)?,
        "name": row.get::<_, String>(3)?,
        "category": row.get::<_, String>(4)?,
        "price_cents": row.get::<_, i64>(5)?,
        "cost_cents": row.get::<_, Option<i64>>(6)?,
        "unit": row.get::<_, String>(7)?,
        "stock_min_milli": row.get::<_, i64>(8)?,
        "stock_milli": row.get::<_, i64>(9)?,
        "active": row.get::<_, i64>(10)? != 0,
        "barcodes": serde_json::from_str::<Value>(&barcodes).unwrap_or_else(|_| json!([])),
    }))
}

const PRODUCT_COLUMNS: &str = "
    p.id, p.barcode, p.internal_code, p.name, p.category, p.price_cents, p.cost_cents,
    p.unit, p.stock_min_milli,
    COALESCE((SELECT SUM(m.delta_milli) FROM stock_moves m WHERE m.product_id = p.id), 0),
    p.active,
    COALESCE((SELECT json_group_array(json_object('barcode', pb.barcode, 'label', pb.label))
              FROM product_barcodes pb WHERE pb.product_id = p.id), '[]')
";

pub fn list_products(
    conn: &Connection,
    query: &str,
    include_inactive: bool,
    limit: i64,
) -> Result<Vec<Value>> {
    let needle = normalize(query);
    let like = format!("%{needle}%");
    let sql = format!(
        "SELECT {PRODUCT_COLUMNS}
         FROM products p
         WHERE (?1 = 0 OR p.active = 1)
           AND (?2 = '' OR p.search_name LIKE ?3 OR p.barcode LIKE ?3 OR p.internal_code LIKE ?3)
         ORDER BY p.name COLLATE NOCASE
         LIMIT ?4"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(
        params![include_inactive as i64, needle, like, limit],
        product_row,
    )?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn find_product(conn: &Connection, code: &str) -> Result<Option<Value>> {
    let sql = format!(
        "SELECT {PRODUCT_COLUMNS}
         FROM products p
         WHERE p.active = 1
           AND (p.barcode = ?1 OR p.internal_code = ?1
                OR EXISTS (SELECT 1 FROM product_barcodes pb
                           WHERE pb.product_id = p.id AND pb.barcode = ?1))
         ORDER BY p.name COLLATE NOCASE
         LIMIT 1"
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query_map(params![code.trim()], product_row)?;
    match rows.next() {
        Some(row) => Ok(Some(row?)),
        None => Ok(None),
    }
}

pub fn get_product(conn: &Connection, id: &str) -> Result<Option<Value>> {
    let sql = format!("SELECT {PRODUCT_COLUMNS} FROM products p WHERE p.id = ?1");
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query_map(params![id], product_row)?;
    match rows.next() {
        Some(row) => Ok(Some(row?)),
        None => Ok(None),
    }
}

pub fn list_customers(conn: &Connection, query: &str) -> Result<Vec<Value>> {
    let like = format!("%{}%", normalize(query));
    let mut stmt = conn.prepare(
        "SELECT c.id, c.name, c.phone, c.note,
            COALESCE((SELECT SUM(total_cents) FROM sales s
                      WHERE s.customer_id = c.id AND s.payment_method = 'fiado'
                        AND s.status = 'cerrada'), 0)
            - COALESCE((SELECT SUM(amount_cents) FROM payments p
                        WHERE p.customer_id = c.id), 0) AS balance_cents,
            (SELECT MAX(created_at) FROM sales s
             WHERE s.customer_id = c.id AND s.status = 'cerrada') AS last_sale
         FROM customers c
         WHERE (?1 = '' OR c.name LIKE ?2 OR c.phone LIKE ?2)
         ORDER BY balance_cents DESC, c.name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map(params![normalize(query), like], |row| {
        Ok(json!({
            "id": row.get::<_, String>(0)?,
            "name": row.get::<_, String>(1)?,
            "phone": row.get::<_, String>(2)?,
            "note": row.get::<_, String>(3)?,
            "balance_cents": row.get::<_, i64>(4)?,
            "last_sale": row.get::<_, Option<i64>>(5)?,
        }))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn list_sales(conn: &Connection, from: i64, to: i64, limit: i64) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT s.id, s.folio, s.device_id, s.created_at, s.subtotal_cents,
                s.discount_cents, s.total_cents, s.paid_cents, s.change_cents,
                s.payment_method, s.customer_id, s.status, s.note, s.cancel_reason,
                (SELECT COUNT(*) FROM sale_items i WHERE i.sale_id = s.id) AS items,
                (SELECT group_concat(i.name, ', ') FROM sale_items i WHERE i.sale_id = s.id) AS summary
         FROM sales s
         WHERE s.created_at >= ?1 AND s.created_at <= ?2
         ORDER BY s.created_at DESC
         LIMIT ?3",
    )?;
    let rows = stmt.query_map(params![from, to, limit], |row| {
        Ok(json!({
            "id": row.get::<_, String>(0)?,
            "folio": row.get::<_, String>(1)?,
            "device_id": row.get::<_, String>(2)?,
            "created_at": row.get::<_, i64>(3)?,
            "subtotal_cents": row.get::<_, i64>(4)?,
            "discount_cents": row.get::<_, i64>(5)?,
            "total_cents": row.get::<_, i64>(6)?,
            "paid_cents": row.get::<_, i64>(7)?,
            "change_cents": row.get::<_, i64>(8)?,
            "payment_method": row.get::<_, String>(9)?,
            "customer_id": row.get::<_, Option<String>>(10)?,
            "status": row.get::<_, String>(11)?,
            "note": row.get::<_, String>(12)?,
            "cancel_reason": row.get::<_, String>(13)?,
            "items": row.get::<_, i64>(14)?,
            "summary": row.get::<_, Option<String>>(15)?,
        }))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn get_sale(conn: &Connection, id: &str) -> Result<Option<Value>> {
    let sale = conn
        .query_row(
            "SELECT id, folio, device_id, created_at, subtotal_cents, discount_cents,
                    total_cents, paid_cents, change_cents, payment_method, customer_id,
                    status, note, cancel_reason
             FROM sales WHERE id = ?1",
            params![id],
            |row| {
                Ok(json!({
                    "id": row.get::<_, String>(0)?,
                    "folio": row.get::<_, String>(1)?,
                    "device_id": row.get::<_, String>(2)?,
                    "created_at": row.get::<_, i64>(3)?,
                    "subtotal_cents": row.get::<_, i64>(4)?,
                    "discount_cents": row.get::<_, i64>(5)?,
                    "total_cents": row.get::<_, i64>(6)?,
                    "paid_cents": row.get::<_, i64>(7)?,
                    "change_cents": row.get::<_, i64>(8)?,
                    "payment_method": row.get::<_, String>(9)?,
                    "customer_id": row.get::<_, Option<String>>(10)?,
                    "status": row.get::<_, String>(11)?,
                    "note": row.get::<_, String>(12)?,
                    "cancel_reason": row.get::<_, String>(13)?,
                }))
            },
        )
        .optional()?;

    let Some(mut sale) = sale else {
        return Ok(None);
    };

    let mut stmt = conn.prepare(
        "SELECT id, product_id, code, name, qty_milli, unit_price_cents,
                unit_cost_cents, discount_cents, subtotal_cents
         FROM sale_items WHERE sale_id = ?1 ORDER BY rowid",
    )?;
    let rows = stmt.query_map(params![id], |row| {
        Ok(json!({
            "id": row.get::<_, String>(0)?,
            "product_id": row.get::<_, Option<String>>(1)?,
            "code": row.get::<_, String>(2)?,
            "name": row.get::<_, String>(3)?,
            "qty_milli": row.get::<_, i64>(4)?,
            "unit_price_cents": row.get::<_, i64>(5)?,
            "unit_cost_cents": row.get::<_, Option<i64>>(6)?,
            "discount_cents": row.get::<_, i64>(7)?,
            "subtotal_cents": row.get::<_, i64>(8)?,
        }))
    })?;
    let mut items = Vec::new();
    for row in rows {
        items.push(row?);
    }
    if let Some(object) = sale.as_object_mut() {
        object.insert("items".to_string(), Value::Array(items));
    }
    Ok(Some(sale))
}

pub fn cash_status(conn: &Connection, device_id: &str) -> Result<Value> {
    let open = conn
        .query_row(
            "SELECT id, opened_at, opening_cents FROM cash_sessions
             WHERE device_id = ?1 AND closed_at IS NULL
             ORDER BY opened_at DESC LIMIT 1",
            params![device_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            },
        )
        .optional()?;

    let Some((session_id, opened_at, opening_cents)) = open else {
        let last = conn
            .query_row(
                "SELECT id, opened_at, closed_at, opening_cents, counted_cents,
                        expected_cents, difference_cents
                 FROM cash_sessions WHERE device_id = ?1
                 ORDER BY opened_at DESC LIMIT 1",
                params![device_id],
                |row| {
                    Ok(json!({
                        "id": row.get::<_, String>(0)?,
                        "opened_at": row.get::<_, i64>(1)?,
                        "closed_at": row.get::<_, Option<i64>>(2)?,
                        "opening_cents": row.get::<_, i64>(3)?,
                        "counted_cents": row.get::<_, Option<i64>>(4)?,
                        "expected_cents": row.get::<_, Option<i64>>(5)?,
                        "difference_cents": row.get::<_, Option<i64>>(6)?,
                    }))
                },
            )
            .optional()?;
        return Ok(json!({"open": false, "last": last}));
    };

    let cash_sales: i64 = conn.query_row(
        "SELECT COALESCE(SUM(total_cents), 0) FROM sales
         WHERE device_id = ?1 AND payment_method = 'efectivo'
           AND status = 'cerrada' AND created_at >= ?2",
        params![device_id, opened_at],
        |row| row.get(0),
    )?;
    let moves_in: i64 = conn.query_row(
        "SELECT COALESCE(SUM(amount_cents), 0) FROM cash_moves
         WHERE session_id = ?1 AND kind = 'in'",
        params![session_id],
        |row| row.get(0),
    )?;
    let moves_out: i64 = conn.query_row(
        "SELECT COALESCE(SUM(amount_cents), 0) FROM cash_moves
         WHERE session_id = ?1 AND kind = 'out'",
        params![session_id],
        |row| row.get(0),
    )?;
    let sales_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sales
         WHERE device_id = ?1 AND payment_method = 'efectivo'
           AND status = 'cerrada' AND created_at >= ?2",
        params![device_id, opened_at],
        |row| row.get(0),
    )?;

    let mut stmt = conn.prepare(
        "SELECT id, kind, amount_cents, reason, created_at FROM cash_moves
         WHERE session_id = ?1 ORDER BY created_at DESC",
    )?;
    let rows = stmt.query_map(params![session_id], |row| {
        Ok(json!({
            "id": row.get::<_, String>(0)?,
            "kind": row.get::<_, String>(1)?,
            "amount_cents": row.get::<_, i64>(2)?,
            "reason": row.get::<_, String>(3)?,
            "created_at": row.get::<_, i64>(4)?,
        }))
    })?;
    let mut moves = Vec::new();
    for row in rows {
        moves.push(row?);
    }

    Ok(json!({
        "open": true,
        "session": {
            "id": session_id,
            "opened_at": opened_at,
            "opening_cents": opening_cents,
        },
        "cash_sales_cents": cash_sales,
        "moves_in_cents": moves_in,
        "moves_out_cents": moves_out,
        "expected_cents": opening_cents + cash_sales + moves_in - moves_out,
        "sales_count": sales_count,
        "moves": moves,
    }))
}

pub fn report(conn: &Connection, from: i64, to: i64) -> Result<Value> {
    let (count, total, discount, paid): (i64, i64, i64, i64) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(total_cents), 0), COALESCE(SUM(discount_cents), 0),
                COALESCE(SUM(paid_cents), 0)
         FROM sales WHERE status = 'cerrada' AND created_at BETWEEN ?1 AND ?2",
        params![from, to],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?;

    let profit: i64 = conn.query_row(
        "SELECT COALESCE(SUM(i.subtotal_cents - (i.unit_cost_cents * i.qty_milli + 500) / 1000), 0)
         FROM sale_items i JOIN sales s ON s.id = i.sale_id
         WHERE s.status = 'cerrada' AND s.created_at BETWEEN ?1 AND ?2
           AND i.unit_cost_cents IS NOT NULL",
        params![from, to],
        |row| row.get(0),
    )?;

    let expenses: i64 = conn.query_row(
        "SELECT COALESCE(SUM(amount_cents), 0) FROM expenses
         WHERE created_at BETWEEN ?1 AND ?2",
        params![from, to],
        |row| row.get(0),
    )?;

    let mut top_stmt = conn.prepare(
        "SELECT i.product_id, i.name, SUM(i.qty_milli), SUM(i.subtotal_cents)
         FROM sale_items i JOIN sales s ON s.id = i.sale_id
         WHERE s.status = 'cerrada' AND s.created_at BETWEEN ?1 AND ?2
         GROUP BY i.product_id, i.name
         ORDER BY SUM(i.subtotal_cents) DESC LIMIT 10",
    )?;
    let top_rows = top_stmt.query_map(params![from, to], |row| {
        Ok(json!({
            "product_id": row.get::<_, Option<String>>(0)?,
            "name": row.get::<_, String>(1)?,
            "qty_milli": row.get::<_, i64>(2)?,
            "total_cents": row.get::<_, i64>(3)?,
        }))
    })?;
    let mut top = Vec::new();
    for row in top_rows {
        top.push(row?);
    }

    let mut method_stmt = conn.prepare(
        "SELECT payment_method, COUNT(*), COALESCE(SUM(total_cents), 0)
         FROM sales WHERE status = 'cerrada' AND created_at BETWEEN ?1 AND ?2
         GROUP BY payment_method ORDER BY 3 DESC",
    )?;
    let method_rows = method_stmt.query_map(params![from, to], |row| {
        Ok(json!({
            "method": row.get::<_, String>(0)?,
            "count": row.get::<_, i64>(1)?,
            "total_cents": row.get::<_, i64>(2)?,
        }))
    })?;
    let mut methods = Vec::new();
    for row in method_rows {
        methods.push(row?);
    }

    let mut day_stmt = conn.prepare(
        "SELECT strftime('%Y-%m-%d', created_at / 1000, 'unixepoch', 'localtime') AS day,
                COUNT(*), COALESCE(SUM(total_cents), 0)
         FROM sales WHERE status = 'cerrada' AND created_at BETWEEN ?1 AND ?2
         GROUP BY day ORDER BY day",
    )?;
    let day_rows = day_stmt.query_map(params![from, to], |row| {
        Ok(json!({
            "day": row.get::<_, String>(0)?,
            "count": row.get::<_, i64>(1)?,
            "total_cents": row.get::<_, i64>(2)?,
        }))
    })?;
    let mut days = Vec::new();
    for row in day_rows {
        days.push(row?);
    }

    Ok(json!({
        "tickets": count,
        "total_cents": total,
        "discount_cents": discount,
        "paid_cents": paid,
        "profit_cents": profit,
        "expenses_cents": expenses,
        "net_cents": profit - expenses,
        "average_ticket_cents": if count > 0 { total / count } else { 0 },
        "top_products": top,
        "by_method": methods,
        "by_day": days,
    }))
}

pub fn bootstrap(conn: &Connection, device_id: &str) -> Result<Value> {
    let recent = list_sales(conn, 0, i64::MAX / 2, 20)?;
    Ok(json!({
        "products": list_products(conn, "", false, 500)?,
        "customers": list_customers(conn, "")?,
        "cash": cash_status(conn, device_id)?,
        "recent_sales": recent,
    }))
}

/// Estado de un préstamo, calculado a partir del saldo y la fecha de vencimiento.
/// `liquidado` si no queda saldo; `vencido` si pasó la fecha y sigue debiendo.
pub fn loan_status(
    amount_cents: i64,
    paid_cents: i64,
    due_at: Option<i64>,
    now: i64,
) -> &'static str {
    if amount_cents - paid_cents <= 0 {
        "liquidado"
    } else if due_at.is_some_and(|due| due < now) {
        "vencido"
    } else {
        "vigente"
    }
}

#[allow(clippy::too_many_arguments)]
fn loan_json(
    id: String,
    customer_id: String,
    customer_name: String,
    amount_cents: i64,
    paid_cents: i64,
    due_at: Option<i64>,
    note: String,
    created_at: i64,
    from_cash: bool,
    now: i64,
) -> Value {
    let balance = (amount_cents - paid_cents).max(0);
    let progress = if amount_cents > 0 {
        (paid_cents.min(amount_cents) * 100) / amount_cents
    } else {
        100
    };
    json!({
        "id": id,
        "customer_id": customer_id,
        "customer_name": customer_name,
        "amount_cents": amount_cents,
        "paid_cents": paid_cents,
        "balance_cents": balance,
        "progress_pct": progress,
        "due_at": due_at,
        "note": note,
        "created_at": created_at,
        "from_cash": from_cash,
        "status": loan_status(amount_cents, paid_cents, due_at, now),
    })
}

/// Préstamos, opcionalmente de un solo cliente. Los vencidos van primero.
pub fn list_loans(conn: &Connection, customer_id: Option<&str>, now: i64) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT l.id, l.customer_id, c.name, l.amount_cents, l.due_at, l.note, l.created_at, l.from_cash,
            COALESCE((SELECT SUM(p.amount_cents) FROM loan_payments p WHERE p.loan_id = l.id), 0)
         FROM loans l JOIN customers c ON c.id = l.customer_id
         WHERE (?1 IS NULL OR l.customer_id = ?1)
         ORDER BY l.created_at DESC",
    )?;
    let rows = stmt.query_map(params![customer_id], |row| {
        Ok(loan_json(
            row.get(0)?,
            row.get(1)?,
            row.get(2)?,
            row.get(3)?,
            row.get(8)?,
            row.get(4)?,
            row.get(5)?,
            row.get(6)?,
            row.get::<_, i64>(7)? != 0,
            now,
        ))
    })?;
    let mut out: Vec<Value> = rows.collect::<rusqlite::Result<_>>()?;
    out.sort_by_key(|loan| if loan["status"] == "vencido" { 0 } else { 1 });
    Ok(out)
}

/// Un préstamo con sus abonos, en orden cronológico.
pub fn loan_detail(conn: &Connection, id: &str, now: i64) -> Result<Option<Value>> {
    let head = conn
        .query_row(
            "SELECT l.id, l.customer_id, c.name, l.amount_cents, l.due_at, l.note, l.created_at, l.from_cash,
                COALESCE((SELECT SUM(p.amount_cents) FROM loan_payments p WHERE p.loan_id = l.id), 0)
             FROM loans l JOIN customers c ON c.id = l.customer_id WHERE l.id = ?1",
            params![id],
            |row| {
                Ok(loan_json(
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(8)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get::<_, i64>(7)? != 0,
                    now,
                ))
            },
        )
        .optional()?;
    let Some(mut loan) = head else {
        return Ok(None);
    };
    let mut stmt = conn.prepare(
        "SELECT id, amount_cents, method, note, created_at FROM loan_payments
         WHERE loan_id = ?1 ORDER BY created_at ASC",
    )?;
    let payments: Vec<Value> = stmt
        .query_map(params![id], |row| {
            Ok(json!({
                "id": row.get::<_, String>(0)?,
                "amount_cents": row.get::<_, i64>(1)?,
                "method": row.get::<_, String>(2)?,
                "note": row.get::<_, String>(3)?,
                "created_at": row.get::<_, i64>(4)?,
            }))
        })?
        .collect::<rusqlite::Result<_>>()?;
    loan["payments"] = json!(payments);
    Ok(Some(loan))
}

/// Resumen para el encabezado de la pantalla de préstamos.
pub fn loan_totals(conn: &Connection, now: i64) -> Result<Value> {
    let loans = list_loans(conn, None, now)?;
    let mut outstanding = 0i64;
    let (mut active, mut overdue) = (0usize, 0usize);
    for loan in &loans {
        match loan["status"].as_str() {
            Some("vigente") => active += 1,
            Some("vencido") => {
                active += 1;
                overdue += 1;
            }
            _ => {}
        }
        outstanding += loan["balance_cents"].as_i64().unwrap_or(0);
    }
    Ok(json!({
        "outstanding_cents": outstanding,
        "active": active,
        "overdue": overdue,
    }))
}
