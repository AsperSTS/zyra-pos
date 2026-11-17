//! Inventario: dinero parado por antigüedad y qué pedir primero.
//!
//! La antigüedad cuenta desde la última venta del producto hasta la última venta de la tienda
//! (no hasta hoy): si la tienda lleva semanas sin vender, nada envejece de más.

use rusqlite::{params, Connection};
use serde::Serialize;
use ts_rs::TS;

use super::super::dashboard::LIVE;
use super::common::data_until;
use crate::error::Result;

const DAY_MS: i64 = 86_400_000;
/// Ventana para medir cuánto sale un producto por día.
const SALES_WINDOW_DAYS: i64 = 90;
/// Se pide cuando alcanza para menos de estos días.
const LOW_COVER_DAYS: f64 = 14.0;
/// Se sugiere pedir lo que alcance para estos días.
const TARGET_COVER_DAYS: f64 = 30.0;
/// Desde cuántos días sin venta el producto cuenta como parado.
const PARKED_FROM_DAYS: i64 = 180;

/// Tramos de antigüedad (días desde la última venta): título y límite superior.
const BUCKETS: [(&str, i64); 5] = [
    ("Se vendió en el último mes", 30),
    ("Entre 1 y 3 meses sin venderse", 90),
    ("Entre 3 y 6 meses sin venderse", 180),
    ("Entre 6 meses y un año sin venderse", 365),
    ("Más de un año o nunca", i64::MAX),
];

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct AgeBucket {
    pub label: String,
    pub products: i64,
    /// Existencia a costo; los productos sin costo no suman.
    pub cents: i64,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ParkedProduct {
    pub product_id: String,
    pub name: String,
    pub unit: String,
    pub stock_milli: i64,
    pub value_cents: i64,
    /// `None` si nunca se ha vendido.
    pub days_since_sale: Option<i64>,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ReorderItem {
    pub product_id: String,
    pub name: String,
    pub unit: String,
    pub stock_milli: i64,
    pub min_milli: i64,
    /// Cuánto sale por día, en milésimas.
    pub daily_milli: i64,
    /// Días que alcanza lo que hay; `None` si no sale nada.
    pub cover_days: Option<f64>,
    pub suggested_milli: i64,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct StockAnalysis {
    pub as_of: Option<i64>,
    pub buckets: Vec<AgeBucket>,
    pub parked_total_cents: i64,
    pub parked: Vec<ParkedProduct>,
    pub reorder: Vec<ReorderItem>,
    /// Productos con existencia y sin costo registrado: no se pueden valuar.
    pub uncosted_products: i64,
}

struct Row {
    id: String,
    name: String,
    unit: String,
    cost_cents: Option<i64>,
    min_milli: i64,
    stock_milli: i64,
    last_sale: Option<i64>,
    sold_milli: i64,
}

pub fn stock_analysis(conn: &Connection, now_ms: i64) -> Result<StockAnalysis> {
    let Some(as_of) = data_until(conn, now_ms)? else {
        return Ok(StockAnalysis {
            as_of: None,
            buckets: empty_buckets(),
            parked_total_cents: 0,
            parked: vec![],
            reorder: vec![],
            uncosted_products: 0,
        });
    };
    let rows = rows(conn, as_of - SALES_WINDOW_DAYS * DAY_MS)?;
    let mut buckets = empty_buckets();
    let mut parked: Vec<ParkedProduct> = Vec::new();
    let mut uncosted = 0;
    for row in rows.iter().filter(|r| r.stock_milli > 0) {
        let days = row.last_sale.map(|ms| ((as_of - ms) / DAY_MS).max(0));
        let value = row
            .cost_cents
            .map_or(0, |c| (row.stock_milli * c + 500) / 1000);
        uncosted += i64::from(row.cost_cents.is_none());
        let slot = BUCKETS
            .iter()
            .position(|(_, limit)| days.is_none_or(|d| d < *limit));
        if let Some(bucket) = slot.and_then(|i| buckets.get_mut(i)) {
            bucket.products += 1;
            bucket.cents += value;
        }
        if days.is_none_or(|d| d >= PARKED_FROM_DAYS) {
            parked.push(ParkedProduct {
                product_id: row.id.clone(),
                name: row.name.clone(),
                unit: row.unit.clone(),
                stock_milli: row.stock_milli,
                value_cents: value,
                days_since_sale: days,
            });
        }
    }
    parked.sort_by(|a, b| {
        b.value_cents
            .cmp(&a.value_cents)
            .then(b.stock_milli.cmp(&a.stock_milli))
            .then_with(|| a.name.cmp(&b.name))
    });
    let parked_total = parked.iter().map(|p| p.value_cents).sum();
    parked.truncate(15);
    Ok(StockAnalysis {
        as_of: Some(as_of),
        buckets,
        parked_total_cents: parked_total,
        parked,
        reorder: reorder(&rows),
        uncosted_products: uncosted,
    })
}

fn empty_buckets() -> Vec<AgeBucket> {
    BUCKETS
        .iter()
        .map(|(label, _)| AgeBucket {
            label: (*label).to_string(),
            products: 0,
            cents: 0,
        })
        .collect()
}

fn rows(conn: &Connection, window_start: i64) -> Result<Vec<Row>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT p.id, p.name, p.unit, p.cost_cents, p.stock_min_milli,
                COALESCE((SELECT SUM(m.delta_milli) FROM stock_moves m WHERE m.product_id = p.id), 0),
                (SELECT MAX(s.created_at) FROM sale_items i JOIN sales s ON s.id = i.sale_id
                  WHERE i.product_id = p.id AND {LIVE}),
                COALESCE((SELECT SUM(i.qty_milli) FROM sale_items i JOIN sales s ON s.id = i.sale_id
                  WHERE i.product_id = p.id AND {LIVE} AND s.created_at >= ?1), 0)
         FROM products p WHERE p.active = 1"
    ))?;
    let rows = stmt.query_map(params![window_start], |r| {
        Ok(Row {
            id: r.get(0)?,
            name: r.get(1)?,
            unit: r.get(2)?,
            cost_cents: r.get(3)?,
            min_milli: r.get(4)?,
            stock_milli: r.get(5)?,
            last_sale: r.get(6)?,
            sold_milli: r.get(7)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Lo que se vende y se está acabando: alcanza para pocos días o ya está bajo el mínimo.
fn reorder(rows: &[Row]) -> Vec<ReorderItem> {
    let mut items: Vec<ReorderItem> = rows
        .iter()
        .filter(|r| r.sold_milli > 0)
        .filter_map(|r| {
            let daily = r.sold_milli as f64 / SALES_WINDOW_DAYS as f64;
            let cover = (r.stock_milli.max(0) as f64) / daily;
            if cover >= LOW_COVER_DAYS && r.stock_milli > r.min_milli {
                return None;
            }
            // Se pide en piezas enteras: redondeo hacia arriba al siguiente múltiplo de 1,000.
            let want = (daily * TARGET_COVER_DAYS - r.stock_milli.max(0) as f64).max(0.0);
            Some(ReorderItem {
                product_id: r.id.clone(),
                name: r.name.clone(),
                unit: r.unit.clone(),
                stock_milli: r.stock_milli,
                min_milli: r.min_milli,
                daily_milli: daily.round() as i64,
                cover_days: Some(cover),
                suggested_milli: (want / 1000.0).ceil() as i64 * 1000,
            })
        })
        .collect();
    items.sort_by(|a, b| {
        a.cover_days
            .partial_cmp(&b.cover_days)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.name.cmp(&b.name))
    });
    items.truncate(25);
    items
}
