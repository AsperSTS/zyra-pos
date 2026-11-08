//! Importación de catálogo (departamentos, productos y saldos iniciales) a eventos v2.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use pos_core::events::payloads::{
    ProductCreatedPayload, StockAdjustedPayload, StockReceivedPayload,
};
use pos_core::money::{Cents, Milli};
use pos_core::text::{normalize_barcode, search_key};
use pos_core::{CoreError, EventKind, FixedClock, NewEvent, Result, Store};
use rusqlite::Connection;

use super::changes::{Change, ChangesTracker};
use super::convert::product_id;
use super::normalize::timestamp_ms;
use super::source::{Balance, Department, Product, StockHistory, User};

const DEFAULT_DEPT: &str = "- SIN DEPARTAMENTO -";

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CatalogReport {
    pub products: usize,
    pub initial_stock_events: usize,
    pub negative_stock_events: usize,
    pub barcodes_fixed: usize,
    pub cost_unknown: usize,
    pub departments_merged: usize,
}

fn fail(e: impl std::fmt::Display) -> CoreError {
    CoreError::msg(e.to_string())
}

pub fn map_users(u_list: &[User]) -> HashMap<i64, String> {
    let mut map = HashMap::new();
    for u in u_list {
        let name = if !u.full_name.trim().is_empty() {
            u.full_name.trim().to_string()
        } else {
            u.username.trim().to_string()
        };
        map.insert(u.id, name);
    }
    map
}

pub fn map_categories(
    conn: &Connection,
    depts: &[Department],
    changes: &mut ChangesTracker,
) -> Result<HashMap<i64, Option<String>>> {
    let default_key = search_key(DEFAULT_DEPT);
    let mut sorted: Vec<&Department> = depts.iter().collect();
    sorted.sort_by_key(|d| d.id);
    let mut canonical: HashMap<String, String> = HashMap::new();
    let mut out = HashMap::new();
    for d in sorted {
        let name = changes.text(
            conn,
            "categories",
            &d.id.to_string(),
            "name",
            &d.name,
            false,
        )?;
        let key = search_key(&name);
        if key == default_key || key == "SIN DEPARTAMENTO" {
            changes.record(
                conn,
                Change::new(
                    "categories",
                    &d.id.to_string(),
                    "name",
                    Some(&d.name),
                    None,
                    "sin_departamento_es_sin_categoria",
                ),
            )?;
            out.insert(d.id, None);
            continue;
        }
        if canonical.contains_key(&key) {
            changes.record(
                conn,
                Change::new(
                    "categories",
                    &d.id.to_string(),
                    "name",
                    Some(&d.name),
                    Some(&name),
                    "departamento_repetido_unido",
                ),
            )?;
        }
        let canon = canonical.entry(key).or_insert(name).clone();
        out.insert(d.id, Some(canon));
    }
    Ok(out)
}

pub fn map_first_seen(history: &[StockHistory], prods: &[Product]) -> HashMap<i64, i64> {
    let mut map = HashMap::new();
    let mut sorted: Vec<&StockHistory> = history.iter().collect();
    sorted.sort_by_key(|h| h.id);
    for h in sorted {
        if let Some(ref ts) = h.when_was {
            map.entry(h.product_id).or_insert_with(|| timestamp_ms(ts));
        }
    }
    for p in prods {
        if let Some(ref ts) = p.checked_at {
            map.entry(p.id).or_insert_with(|| timestamp_ms(ts));
        }
    }
    map
}

pub fn balances_by_product(balances: &[Balance]) -> Result<HashMap<i64, i64>> {
    let mut sums = HashMap::new();
    for b in balances {
        let milli = match b.quantity {
            Some(q) => super::normalize::float_to_milli(q)
                .map(|r| r.value)
                .ok_or_else(|| fail("cantidad no convertible"))?,
            None => 0,
        };
        *sums.entry(b.product_id).or_insert(0) += milli;
    }
    Ok(sums)
}

fn resolve_barcode(
    p: &Product,
    used: &mut HashSet<String>,
    changes: &mut ChangesTracker,
    conn: &Connection,
) -> Result<String> {
    let raw_code = p.code.trim().to_string();
    let mut code = normalize_barcode(&raw_code);
    if code != raw_code {
        changes.record(
            conn,
            Change::new(
                "products",
                &p.id.to_string(),
                "barcode",
                Some(&raw_code),
                Some(&code),
                "codigo_sin_espacios_ni_guiones",
            ),
        )?;
    }
    if code.is_empty() || used.contains(&code) {
        let fixed = format!(
            "{}-{}",
            if code.is_empty() { "SIN-CODIGO" } else { &code },
            p.id
        );
        changes.record(
            conn,
            Change::new(
                "products",
                &p.id.to_string(),
                "barcode",
                Some(&code),
                Some(&fixed),
                "codigo_repetido_o_vacio",
            ),
        )?;
        code = fixed;
    }
    used.insert(code.clone());
    Ok(code)
}

fn resolve_cost(
    p: &Product,
    changes: &mut ChangesTracker,
    conn: &Connection,
) -> Result<Option<i64>> {
    let cost = changes.money(conn, "products", &p.id.to_string(), "cost_price", p.cost)?;
    if cost == Some(0) {
        changes.record(
            conn,
            Change::new(
                "products",
                &p.id.to_string(),
                "cost_price",
                Some("0"),
                None,
                "costo_cero_es_desconocido",
            ),
        )?;
        Ok(None)
    } else {
        Ok(cost)
    }
}

fn make_stock_event(pid: &str, initial_stock: i64, cost: Option<i64>) -> Result<Option<NewEvent>> {
    if initial_stock > 0 {
        let ev = NewEvent::new(
            "stock.received",
            serde_json::to_value(StockReceivedPayload {
                move_id: Some(format!("{pid}:init")),
                product_id: pid.to_string(),
                qty_milli: Milli(initial_stock),
                unit_cost_cents: cost.map(Cents),
                supplier: None,
                reference: Some("Saldo inicial importado".into()),
                note: Some("Saldo importado de Eleventa".into()),
                reason: "recepcion".into(),
            })
            .map_err(fail)?,
        );
        Ok(Some(ev))
    } else if initial_stock < 0 {
        let ev = NewEvent::new(
            "stock.adjusted",
            serde_json::to_value(StockAdjustedPayload {
                move_id: format!("{pid}:init"),
                product_id: pid.to_string(),
                delta_milli: Milli(initial_stock),
                reason: "otro".into(),
                note: Some("Saldo inicial negativo importado".into()),
            })
            .map_err(fail)?,
        );
        Ok(Some(ev))
    } else {
        Ok(None)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn import_products(
    store: &mut Store,
    clock: &Arc<FixedClock>,
    products: &[Product],
    balances: &[Balance],
    category_of: &HashMap<i64, Option<String>>,
    first_seen: &HashMap<i64, i64>,
    uncancelled_sales: &HashMap<String, i64>,
    changes: &mut ChangesTracker,
) -> Result<HashMap<String, String>> {
    let stock_of = balances_by_product(balances)?;
    let mut used = HashSet::new();
    let mut sorted: Vec<&Product> = products.iter().collect();
    sorted.sort_by_key(|p| p.id);
    let mut code_to_pid = HashMap::new();

    for p in sorted {
        let (raw_code, code, pid) = emit_single_product(
            store,
            clock,
            p,
            &mut used,
            category_of,
            first_seen,
            &stock_of,
            uncancelled_sales,
            changes,
        )?;
        if !raw_code.is_empty() {
            code_to_pid.entry(raw_code).or_insert_with(|| pid.clone());
        }
        code_to_pid.insert(code, pid);
    }
    Ok(code_to_pid)
}

#[allow(clippy::too_many_arguments)]
fn emit_single_product(
    store: &mut Store,
    clock: &Arc<FixedClock>,
    p: &Product,
    used: &mut HashSet<String>,
    category_of: &HashMap<i64, Option<String>>,
    first_seen: &HashMap<i64, i64>,
    stock_of: &HashMap<i64, i64>,
    uncancelled_sales: &HashMap<String, i64>,
    changes: &mut ChangesTracker,
) -> Result<(String, String, String)> {
    let raw_code = p.code.trim().to_string();
    let code = resolve_barcode(p, used, changes, &store.conn)?;
    let pid_str = product_id(p.id);
    let (payload, cost) =
        build_created_payload(p, &code, &pid_str, category_of, changes, &store.conn)?;
    let created_at_ms = first_seen.get(&p.id).copied().unwrap_or(1_680_782_000_000);

    clock.set(created_at_ms);
    let mut events = vec![NewEvent::new(
        EventKind::ProductCreated.as_str(),
        serde_json::to_value(&payload).map_err(fail)?,
    )];

    let bal_qty = stock_of.get(&p.id).copied().unwrap_or(0);
    let sold_qty = if !raw_code.is_empty() && code == raw_code {
        uncancelled_sales.get(&raw_code).copied().unwrap_or(0)
    } else {
        0
    };
    if let Some(stk_ev) = make_stock_event(&pid_str, bal_qty + sold_qty, cost)? {
        events.push(stk_ev);
    }
    store.emit_batch(None, events)?;
    Ok((raw_code, code, pid_str))
}

fn build_created_payload(
    p: &Product,
    code: &str,
    pid_str: &str,
    category_of: &HashMap<i64, Option<String>>,
    changes: &mut ChangesTracker,
    conn: &Connection,
) -> Result<(ProductCreatedPayload, Option<i64>)> {
    let pref = p.id.to_string();
    let name = changes.text(conn, "products", &pref, "name", &p.description, false)?;
    let cost = resolve_cost(p, changes, conn)?;
    let price = changes
        .money(conn, "products", &pref, "sale_price", p.price)?
        .ok_or_else(|| CoreError::msg(format!("producto {}: precio nulo", p.id)))?;
    let stock_min = changes
        .qty_float(conn, "products", &pref, "stock_min", p.stock_min)?
        .unwrap_or(0);
    let category = p
        .dept
        .and_then(|d| category_of.get(&d).cloned().flatten())
        .unwrap_or_default();

    Ok((
        ProductCreatedPayload {
            product_id: pid_str.to_string(),
            barcode: code.to_string(),
            internal_code: None,
            search_name: search_key(&name),
            name,
            category,
            unit: "PIEZA".into(),
            price_cents: Cents(price),
            cost_cents: cost.map(Cents),
            stock_min_milli: Some(Milli(stock_min)),
            active: !p.deleted,
            sat_key: None,
            sat_unit: None,
        },
        cost,
    ))
}
