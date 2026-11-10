//! Consultas de lectura para pedidos y apartados (R68–R70).

use std::collections::HashMap;

use rusqlite::{params, Connection, Row};

use crate::dto::{OrderDeposit, OrderDetail, OrderItem};
use crate::error::Result;

fn get_order_items(conn: &Connection, order_id: &str) -> Result<Vec<OrderItem>> {
    let mut stmt = conn.prepare(
        "SELECT id, order_id, product_id, name, qty_milli, unit_price_cents, subtotal_cents
         FROM order_items
         WHERE order_id = ?1
         ORDER BY rowid ASC",
    )?;
    let rows = stmt.query_map(params![order_id], |r| {
        Ok(OrderItem {
            id: r.get(0)?,
            order_id: r.get(1)?,
            product_id: r.get(2)?,
            name: r.get(3)?,
            qty_milli: r.get(4)?,
            unit_price_cents: r.get(5)?,
            subtotal_cents: r.get(6)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

fn get_order_deposits(conn: &Connection, order_id: &str) -> Result<Vec<OrderDeposit>> {
    let mut stmt = conn.prepare(
        "SELECT id, order_id, amount_cents, method, note, created_at
         FROM order_deposits
         WHERE order_id = ?1
         ORDER BY created_at ASC",
    )?;
    let rows = stmt.query_map(params![order_id], |r| {
        Ok(OrderDeposit {
            id: r.get(0)?,
            order_id: r.get(1)?,
            amount_cents: r.get(2)?,
            method: r.get(3)?,
            note: r.get(4)?,
            created_at: r.get(5)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

const ORDER_SELECT_SQL: &str = "
    SELECT
        o.id,
        o.kind,
        o.customer_id,
        COALESCE(c.name, '') as customer_name,
        COALESCE(c.phone, '') as customer_phone,
        CASE
            WHEN oc.order_id IS NOT NULL THEN 'cancelled'
            WHEN od.order_id IS NOT NULL THEN 'delivered'
            WHEN orr.order_id IS NOT NULL THEN 'ready'
            ELSE 'pending'
        END as status,
        o.total_cents,
        (o.initial_deposit_cents + COALESCE((SELECT SUM(amount_cents) FROM order_deposits WHERE order_id = o.id), 0)) as deposit_cents,
        o.due_date,
        o.note,
        o.created_at,
        orr.ready_at,
        od.delivered_at,
        oc.cancelled_at,
        oc.reason as cancel_reason,
        od.sale_id
    FROM orders o
    LEFT JOIN customers c ON c.id = o.customer_id
    LEFT JOIN order_ready orr ON orr.order_id = o.id
    LEFT JOIN order_deliveries od ON od.order_id = o.id
    LEFT JOIN order_cancellations oc ON oc.order_id = o.id
";

fn order_row_mapper(r: &Row<'_>) -> rusqlite::Result<OrderDetail> {
    let total_cents: i64 = r.get(6)?;
    let deposit_cents: i64 = r.get(7)?;
    let balance_cents = total_cents - deposit_cents;
    Ok(OrderDetail {
        id: r.get(0)?,
        kind: r.get(1)?,
        customer_id: r.get(2)?,
        customer_name: r.get(3)?,
        customer_phone: r.get(4)?,
        status: r.get(5)?,
        total_cents,
        deposit_cents,
        balance_cents,
        due_date: r.get(8)?,
        note: r.get(9)?,
        created_at: r.get(10)?,
        ready_at: r.get(11)?,
        delivered_at: r.get(12)?,
        cancelled_at: r.get(13)?,
        cancel_reason: r.get(14)?,
        sale_id: r.get(15)?,
        items: Vec::new(),
        deposits: Vec::new(),
    })
}

fn placeholders(n: usize) -> String {
    (1..=n)
        .map(|i| format!("?{i}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// Consulta 1 de 2: todas las líneas de la tanda, agrupadas por pedido.
fn items_by_order(conn: &Connection, ids: &[&str]) -> Result<HashMap<String, Vec<OrderItem>>> {
    let sql = format!(
        "SELECT id, order_id, product_id, name, qty_milli, unit_price_cents, subtotal_cents
         FROM order_items
         WHERE order_id IN ({})
         ORDER BY rowid ASC",
        placeholders(ids.len())
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(ids.iter().copied()), |r| {
        Ok(OrderItem {
            id: r.get(0)?,
            order_id: r.get(1)?,
            product_id: r.get(2)?,
            name: r.get(3)?,
            qty_milli: r.get(4)?,
            unit_price_cents: r.get(5)?,
            subtotal_cents: r.get(6)?,
        })
    })?;
    let mut map: HashMap<String, Vec<OrderItem>> = HashMap::new();
    for row in rows {
        let it = row?;
        map.entry(it.order_id.clone()).or_default().push(it);
    }
    Ok(map)
}

/// Consulta 2 de 2: todos los depósitos de la tanda, agrupados por pedido.
fn deposits_by_order(
    conn: &Connection,
    ids: &[&str],
) -> Result<HashMap<String, Vec<OrderDeposit>>> {
    let sql = format!(
        "SELECT id, order_id, amount_cents, method, note, created_at
         FROM order_deposits
         WHERE order_id IN ({})
         ORDER BY created_at ASC",
        placeholders(ids.len())
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(ids.iter().copied()), |r| {
        Ok(OrderDeposit {
            id: r.get(0)?,
            order_id: r.get(1)?,
            amount_cents: r.get(2)?,
            method: r.get(3)?,
            note: r.get(4)?,
            created_at: r.get(5)?,
        })
    })?;
    let mut map: HashMap<String, Vec<OrderDeposit>> = HashMap::new();
    for row in rows {
        let dp = row?;
        map.entry(dp.order_id.clone()).or_default().push(dp);
    }
    Ok(map)
}

fn attach_items_and_deposits_batch(conn: &Connection, orders: &mut [OrderDetail]) -> Result<()> {
    if orders.is_empty() {
        return Ok(());
    }
    let ids: Vec<String> = orders.iter().map(|o| o.id.clone()).collect();
    let id_refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let mut items_map = items_by_order(conn, &id_refs)?;
    let mut dep_map = deposits_by_order(conn, &id_refs)?;
    for o in orders {
        if let Some(its) = items_map.remove(&o.id) {
            o.items = its;
        }
        if let Some(deps) = dep_map.remove(&o.id) {
            o.deposits = deps;
        }
    }
    Ok(())
}

pub fn list_orders(
    conn: &Connection,
    status_filter: Option<&str>,
    kind_filter: Option<&str>,
    limit: i64,
) -> Result<Vec<OrderDetail>> {
    let sql = format!(
        "{ORDER_SELECT_SQL}
         WHERE (?1 IS NULL OR (
             CASE
                 WHEN oc.order_id IS NOT NULL THEN 'cancelled'
                 WHEN od.order_id IS NOT NULL THEN 'delivered'
                 WHEN orr.order_id IS NOT NULL THEN 'ready'
                 ELSE 'pending'
             END = ?1
         ))
         AND (?2 IS NULL OR o.kind = ?2)
         ORDER BY o.created_at DESC
         LIMIT ?3"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![status_filter, kind_filter, limit], order_row_mapper)?;
    let mut orders = Vec::new();
    for ord in rows {
        orders.push(ord?);
    }
    attach_items_and_deposits_batch(conn, &mut orders)?;
    Ok(orders)
}

pub fn get_order(conn: &Connection, order_id: &str) -> Result<Option<OrderDetail>> {
    let sql = format!("{ORDER_SELECT_SQL} WHERE o.id = ?1 LIMIT 1");
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query_map(params![order_id], order_row_mapper)?;
    match rows.next() {
        Some(row) => {
            let mut order = row?;
            order.items = get_order_items(conn, &order.id)?;
            order.deposits = get_order_deposits(conn, &order.id)?;
            Ok(Some(order))
        }
        None => Ok(None),
    }
}

pub fn list_orders_due_today(
    conn: &Connection,
    today_start_ms: i64,
    today_end_ms: i64,
) -> Result<Vec<OrderDetail>> {
    let orders = list_orders(conn, None, None, 1000)?;
    let filtered = orders
        .into_iter()
        .filter(|o| {
            (o.status == "pending" || o.status == "ready")
                && o.due_date
                    .is_some_and(|d| d >= today_start_ms && d <= today_end_ms)
        })
        .collect();
    Ok(filtered)
}
