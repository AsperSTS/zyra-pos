//! Importación de ventas y cancelaciones a eventos v2.

use std::collections::HashMap;
use std::sync::Arc;

use pos_core::events::payloads::{
    SaleCancelledPayload, SaleCompletedPayload, SaleItemPayload, SalePaymentPayload,
};
use pos_core::money::{Cents, Milli};
use pos_core::{CoreError, EventKind, FixedClock, NewEvent, Result, Store};
use rusqlite::Connection;

use super::changes::{Change, ChangesTracker};
use super::convert::product_id;
use super::normalize::timestamp_ms;
use super::source::{SaleTicket, SaleTicketArticle};

fn fail(e: impl std::fmt::Display) -> CoreError {
    CoreError::msg(e.to_string())
}

pub fn import_sales(
    store: &mut Store,
    clock: &Arc<FixedClock>,
    sales: &[SaleTicket],
    articles: &[SaleTicketArticle],
    code_to_pid: &HashMap<String, String>,
    changes: &mut ChangesTracker,
) -> Result<()> {
    let mut by_ticket: HashMap<i64, Vec<&SaleTicketArticle>> = HashMap::new();
    for a in articles {
        by_ticket.entry(a.ticket_id).or_default().push(a);
    }
    let mut sorted: Vec<&SaleTicket> = sales.iter().collect();
    sorted.sort_by_key(|s| s.id);

    for s in sorted {
        if s.is_open {
            record_open_ticket(store, s, by_ticket.get(&s.id), changes)?;
            continue;
        }
        let items = match by_ticket.get(&s.id) {
            Some(arts) => build_sale_items(arts, code_to_pid, changes, &store.conn)?,
            None => Vec::new(),
        };
        emit_single_sale(store, clock, s, items, changes)?;
    }
    Ok(())
}

fn record_open_ticket(
    store: &Store,
    s: &SaleTicket,
    arts: Option<&Vec<&SaleTicketArticle>>,
    changes: &mut ChangesTracker,
) -> Result<()> {
    changes.record(
        &store.conn,
        Change::new(
            "sales",
            &s.id.to_string(),
            "status",
            Some("abierto"),
            None,
            "ticket_abierto_no_importado",
        ),
    )?;
    if let Some(items) = arts {
        for a in items {
            changes.record(
                &store.conn,
                Change::new(
                    "sale_items",
                    &a.id.to_string(),
                    "sale_id",
                    Some(&s.id.to_string()),
                    None,
                    "linea_de_ticket_abierto_no_importada",
                ),
            )?;
        }
    }
    Ok(())
}

fn build_sale_items(
    arts: &[&SaleTicketArticle],
    code_to_pid: &HashMap<String, String>,
    changes: &mut ChangesTracker,
    conn: &Connection,
) -> Result<Vec<SaleItemPayload>> {
    let mut sorted = arts.to_vec();
    sorted.sort_by_key(|a| a.id);
    let mut items = Vec::with_capacity(sorted.len());
    for a in sorted {
        items.push(convert_article(a, code_to_pid, changes, conn)?);
    }
    Ok(items)
}

fn convert_article(
    a: &SaleTicketArticle,
    code_to_pid: &HashMap<String, String>,
    changes: &mut ChangesTracker,
    conn: &Connection,
) -> Result<SaleItemPayload> {
    let lid = a.id.to_string();
    let qty = changes
        .qty_float(conn, "sale_items", &lid, "quantity", a.quantity)?
        .unwrap_or(0);
    let list_p = changes
        .money(conn, "sale_items", &lid, "list_price", a.list_price)?
        .unwrap_or(0);
    let unit_p = changes
        .money(conn, "sale_items", &lid, "unit_price", a.unit_price)?
        .unwrap_or(0);
    let sub = changes
        .money(conn, "sale_items", &lid, "subtotal", a.total)?
        .unwrap_or(0);
    let profit = changes
        .money(conn, "sale_items", &lid, "profit", a.profit)?
        .unwrap_or(0);

    let cost_total = sub - profit;
    let unit_cost = if cost_total <= 0 || qty <= 0 {
        None
    } else {
        Some(cost_total.checked_mul(1000).unwrap_or(cost_total) / qty)
    };
    let discount = if list_p > unit_p && qty > 0 {
        ((list_p - unit_p).checked_mul(qty).unwrap_or(0) / 1000).max(0)
    } else {
        0
    };
    let clean_code = a.product_code.trim().to_string();
    let pid = code_to_pid.get(&clean_code).cloned();
    let name = changes.text(conn, "sale_items", &lid, "name", &a.product_name, false)?;

    Ok(SaleItemPayload {
        item_id: format!("ELV-ART-{}", a.id),
        product_id: pid,
        code: clean_code,
        name,
        unit: "PIEZA".into(),
        qty: Milli(qty),
        list_price: Cents(list_p),
        unit_price: Cents(unit_p),
        unit_cost: unit_cost.map(Cents),
        discount: Cents(discount),
        subtotal: Cents(sub),
        price_override_reason: None,
        promo_id: None,
        tax_rate_bp: None,
    })
}

fn build_completed_payload(
    s: &SaleTicket,
    items: Vec<SaleItemPayload>,
    changes: &mut ChangesTracker,
    conn: &Connection,
) -> Result<(String, SaleCompletedPayload)> {
    let sid = product_id(s.id);
    let sref = s.id.to_string();
    let total = changes
        .money(conn, "sales", &sref, "total", s.total)?
        .unwrap_or(0);
    let payment = changes
        .money(conn, "sales", &sref, "payment", s.payment)?
        .unwrap_or(0);
    let change = if payment > total { payment - total } else { 0 };

    let nota = pos_core::text::clean(&s.notes);
    let sale = serde_json::json!({
        "id": sid,
        "folio": s.folio.to_string(),
        "sale_number": s.folio,
        "cash_session_id": null,
        "customer_id": null,
        "order_id": null,
        "subtotal_cents": total,
        "discount_cents": 0,
        "total_cents": total,
        "paid_cents": payment,
        "change_cents": change,
        "payment_method": "efectivo",
        "note": if s.notes.trim().is_empty() { String::new() } else { nota },
        "status": "cerrada",
    });
    let pago = SalePaymentPayload {
        method: "efectivo".into(),
        amount: Cents(payment),
        reference: None,
    };
    let payload = SaleCompletedPayload {
        sale,
        items: items
            .iter()
            .map(serde_json::to_value)
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(fail)?,
        payments: vec![serde_json::to_value(&pago).map_err(fail)?],
    };
    Ok((sid, payload))
}

fn emit_single_sale(
    store: &mut Store,
    clock: &Arc<FixedClock>,
    s: &SaleTicket,
    items: Vec<SaleItemPayload>,
    changes: &mut ChangesTracker,
) -> Result<()> {
    let date_ms = s
        .date
        .as_ref()
        .map(timestamp_ms)
        .unwrap_or(1_680_782_000_000);
    clock.set(date_ms);

    let (sid, completed) = build_completed_payload(s, items, changes, &store.conn)?;

    let mut events = vec![NewEvent::new(
        EventKind::SaleCompleted.as_str(),
        serde_json::to_value(&completed).map_err(fail)?,
    )];

    if s.is_cancelled {
        events.push(NewEvent::new(
            EventKind::SaleCancelled.as_str(),
            serde_json::to_value(SaleCancelledPayload {
                sale_id: sid,
                cancel_id: Some(format!("ELV-CAN-{}", s.id)),
                reason: "Cancelada en Eleventa".into(),
                restored_stock: true,
            })
            .map_err(fail)?,
        ));
    }
    store.emit_batch(None, events)?;
    Ok(())
}
