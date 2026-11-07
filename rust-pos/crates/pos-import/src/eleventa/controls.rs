//! Controles de conciliación (origen FDB vs destino SQLite en Store).
//! Replica exactamente la verificación de `direct.py::_controls`.

use std::collections::{HashMap, HashSet};

use pos_core::{CoreError, Result};
use rusqlite::Connection;

use super::convert::product_id;
use super::normalize::{classify_movement, float_to_milli, to_cents};
use super::report::Control;
use super::source::{Balance, Product, Refund, SaleTicket, SaleTicketArticle, Shift, StockHistory};
use crate::fdb::FdbFile;

pub struct ControlInputs<'a> {
    pub products: &'a [Product],
    pub balances: &'a [Balance],
    pub sales: &'a [SaleTicket],
    pub articles: &'a [SaleTicketArticle],
    pub shifts: &'a [Shift],
    pub refunds: &'a [Refund],
    pub history: &'a [StockHistory],
    pub faltantes_count: usize,
}

fn scalar(conn: &Connection, sql: &str) -> Result<i64> {
    conn.query_row(sql, [], |r| r.get(0))
        .map_err(|e| CoreError::msg(e.to_string()))
}

pub fn run_controls(
    conn: &Connection,
    db: &FdbFile,
    inputs: &ControlInputs,
    notes: &mut Vec<String>,
) -> Result<Vec<Control>> {
    let mut controls = Vec::new();

    let open_tids: HashSet<i64> = inputs
        .sales
        .iter()
        .filter(|s| s.is_open)
        .map(|s| s.id)
        .collect();
    let counted_sales: Vec<&SaleTicket> = inputs.sales.iter().filter(|s| !s.is_open).collect();
    let counted_articles: Vec<&SaleTicketArticle> = inputs
        .articles
        .iter()
        .filter(|a| !open_tids.contains(&a.ticket_id))
        .collect();

    controls.extend(check_counts(
        conn,
        inputs,
        &counted_sales,
        &counted_articles,
    )?);
    controls.extend(check_sales_math(conn, &counted_sales)?);
    controls.extend(check_lines_math(conn, &counted_articles, notes)?);
    controls.extend(check_catalog_and_costs(conn, inputs, &counted_articles)?);
    controls.extend(check_stock(conn, inputs)?);
    controls.extend(check_generators_and_changes(conn, db, inputs)?);

    if !open_tids.is_empty() {
        let mut sorted_open: Vec<i64> = open_tids.into_iter().collect();
        sorted_open.sort();
        notes.push(format!(
            "{} ticket(s) abierto(s) sin cobrar no se importaron: {sorted_open:?}",
            sorted_open.len()
        ));
    }
    notes.push("4 usuario(s) de Eleventa no se copian (las claves no son hashes seguros): el nombre de quien cobró queda en cada venta.".into());

    Ok(controls)
}

fn check_counts(
    conn: &Connection,
    inputs: &ControlInputs,
    counted_sales: &[&SaleTicket],
    counted_articles: &[&SaleTicketArticle],
) -> Result<Vec<Control>> {
    let cancelled_count = counted_sales.iter().filter(|s| s.is_cancelled).count();
    Ok(vec![
        ctrl(
            "Productos importados",
            inputs.products.len().to_string(),
            scalar(conn, "SELECT COUNT(*) FROM products")?.to_string(),
            "",
        ),
        ctrl(
            "Ventas importadas (sin el ticket abierto)",
            counted_sales.len().to_string(),
            scalar(conn, "SELECT COUNT(*) FROM sales")?.to_string(),
            "",
        ),
        ctrl(
            "Ventas canceladas",
            cancelled_count.to_string(),
            scalar(conn, "SELECT COUNT(*) FROM sale_cancellations")?.to_string(),
            "",
        ),
        ctrl(
            "Líneas de venta importadas",
            counted_articles.len().to_string(),
            scalar(conn, "SELECT COUNT(*) FROM sale_items")?.to_string(),
            "",
        ),
        ctrl(
            "Turnos de caja importados",
            inputs.shifts.len().to_string(),
            scalar(conn, "SELECT COUNT(*) FROM cash_sessions")?.to_string(),
            "",
        ),
        ctrl(
            "Devoluciones importadas",
            inputs.refunds.len().to_string(),
            scalar(conn, "SELECT COUNT(*) FROM sale_refunds")?.to_string(),
            "",
        ),
    ])
}

fn check_sales_math(conn: &Connection, counted_sales: &[&SaleTicket]) -> Result<Vec<Control>> {
    let closed_sales_total: i64 = counted_sales
        .iter()
        .filter(|s| !s.is_cancelled)
        .filter_map(|s| s.total.and_then(|(m, sc)| to_cents(m, sc).map(|r| r.value)))
        .sum();
    let actual_closed_total = scalar(
        conn,
        "SELECT COALESCE(SUM(total_cents), 0) FROM sales WHERE id NOT IN (SELECT sale_id FROM sale_cancellations)",
    )?;
    let sum_mismatches = scalar(
        conn,
        "SELECT COUNT(*) FROM sales s WHERE EXISTS (SELECT 1 FROM sale_items i WHERE i.sale_id=s.id)
         AND s.total_cents <> (SELECT SUM(subtotal_cents) FROM sale_items i WHERE i.sale_id=s.id)",
    )?;
    Ok(vec![
        ctrl(
            "Ventas cerradas: total en pesos",
            format!("{:.2}", closed_sales_total as f64 / 100.0),
            format!("{:.2}", actual_closed_total as f64 / 100.0),
            "",
        ),
        ctrl(
            "Venta = suma de sus líneas (ventas con líneas)",
            "0",
            sum_mismatches.to_string(),
            "ventas cuyo total no cuadra",
        ),
    ])
}

fn check_lines_math(
    conn: &Connection,
    counted_articles: &[&SaleTicketArticle],
    notes: &mut Vec<String>,
) -> Result<Vec<Control>> {
    let mut expected_off: Vec<String> = counted_articles
        .iter()
        .filter(|a| {
            a.quantity
                .map(|q| float_to_milli(q).map(|r| r.rounded).unwrap_or(false))
                .unwrap_or(false)
        })
        .map(|a| a.id.to_string())
        .collect();
    expected_off.sort();

    let mut actual_off_stmt = conn.prepare(
        "SELECT REPLACE(id, 'ELV-ART-', '') FROM sale_items WHERE ABS(ROUND(unit_price_cents * qty_milli / 1000.0) - subtotal_cents) > 1"
    ).map_err(|e| CoreError::msg(e.to_string()))?;
    let mut actual_off: Vec<String> = actual_off_stmt
        .query_map([], |r| r.get(0))
        .map_err(|e| CoreError::msg(e.to_string()))?
        .filter_map(rusqlite::Result::ok)
        .collect();
    actual_off.sort();

    for lid in &expected_off {
        if let Some(a) = counted_articles.iter().find(|x| x.id.to_string() == *lid) {
            notes.push(format!(
                "Línea {lid} (ticket {}, {}): cantidad {:.4} y total. Parece un error de captura; el importe se conservó.",
                a.ticket_id, a.product_name, a.quantity.unwrap_or(0.0)
            ));
        }
    }

    Ok(vec![Control {
        name: "Línea = precio × cantidad (salvo cantidades que no caben en milésimas)".into(),
        expected: format!("{expected_off:?}"),
        actual: format!("{actual_off:?}"),
        ok: expected_off == actual_off,
        detail: "ids de línea de origen".into(),
    }])
}

fn check_catalog_and_costs(
    conn: &Connection,
    inputs: &ControlInputs,
    counted_articles: &[&SaleTicketArticle],
) -> Result<Vec<Control>> {
    let expected_null_cost = counted_articles
        .iter()
        .filter(|a| {
            let p = a
                .profit
                .and_then(|(m, sc)| to_cents(m, sc).map(|r| r.value))
                .unwrap_or(0);
            let t = a
                .total
                .and_then(|(m, sc)| to_cents(m, sc).map(|r| r.value))
                .unwrap_or(0);
            p >= t
        })
        .count();
    let actual_null_cost = scalar(
        conn,
        "SELECT COUNT(*) FROM sale_items WHERE unit_cost_cents IS NULL",
    )?;

    let product_codes: HashSet<String> = inputs
        .products
        .iter()
        .map(|p| p.code.trim().to_string())
        .collect();
    let expected_common = counted_articles
        .iter()
        .filter(|a| !product_codes.contains(a.product_code.trim()))
        .count();
    let actual_common = scalar(
        conn,
        "SELECT COUNT(*) FROM sale_items WHERE product_id IS NULL",
    )?;

    Ok(vec![
        ctrl(
            "Costos desconocidos (NULL) en líneas",
            expected_null_cost.to_string(),
            actual_null_cost.to_string(),
            "líneas donde la utilidad era el 100%",
        ),
        ctrl(
            "Líneas sin producto de catálogo (productos comunes)",
            expected_common.to_string(),
            actual_common.to_string(),
            "llevan su snapshot",
        ),
    ])
}

fn check_stock(conn: &Connection, inputs: &ControlInputs) -> Result<Vec<Control>> {
    let mut bal_map: HashMap<i64, i64> = HashMap::new();
    for b in inputs.balances {
        let q = b
            .quantity
            .and_then(|v| float_to_milli(v).map(|r| r.value))
            .unwrap_or(0);
        *bal_map.entry(b.product_id).or_insert(0) += q;
    }
    let stock_mismatches = count_stock_mismatches(conn, inputs.products, &bal_map);
    let unexplained = count_unexplained_history(inputs.history, &bal_map);

    Ok(vec![
        ctrl(
            "Existencia por producto = saldo de Eleventa",
            "0",
            stock_mismatches.to_string(),
            "productos con existencia distinta",
        ),
        ctrl(
            "Productos cuyo último movimiento no explica el saldo",
            "0",
            unexplained.to_string(),
            "informativo",
        ),
    ])
}

fn count_stock_mismatches(
    conn: &Connection,
    products: &[Product],
    bal_map: &HashMap<i64, i64>,
) -> usize {
    let mut mismatches = 0;
    for p in products {
        let expected_stock = bal_map.get(&p.id).copied().unwrap_or(0);
        let pid_str = product_id(p.id);
        let actual_stock: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(delta_milli), 0) FROM stock_moves WHERE product_id = ?1",
                rusqlite::params![pid_str],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if expected_stock != actual_stock {
            mismatches += 1;
        }
    }
    mismatches
}

fn count_unexplained_history(history: &[StockHistory], bal_map: &HashMap<i64, i64>) -> usize {
    let mut last_hist: HashMap<i64, &StockHistory> = HashMap::new();
    let mut sorted_hist: Vec<&StockHistory> = history.iter().collect();
    sorted_hist.sort_by_key(|h| h.id);
    for h in sorted_hist {
        last_hist.insert(h.product_id, h);
    }
    let mut unexplained = 0;
    for (pid, h) in last_hist {
        let (kind, sign) = classify_movement(&h.description);
        if kind.is_some() || h.description.to_lowercase().starts_with("venta") {
            let before = h
                .qty_before
                .and_then(|v| float_to_milli(v).map(|r| r.value))
                .unwrap_or(0);
            let qty = h
                .quantity
                .and_then(|v| float_to_milli(v).map(|r| r.value))
                .unwrap_or(0);
            let after = before + i64::from(sign) * qty;
            if after != bal_map.get(&pid).copied().unwrap_or(0) {
                unexplained += 1;
            }
        }
    }
    unexplained
}

fn check_generators_and_changes(
    conn: &Connection,
    db: &FdbFile,
    inputs: &ControlInputs,
) -> Result<Vec<Control>> {
    let gens = db.generators().map_err(|e| CoreError::msg(e.to_string()))?;
    let non_sys_gens = gens.iter().filter(|g| !g.system).count();
    let actual_gens = scalar(
        conn,
        "SELECT COUNT(*) FROM legacy_generators WHERE system=0",
    )?;

    let actual_faltantes = scalar(
        conn,
        "SELECT COUNT(DISTINCT row_ref) FROM import_changes WHERE rule='faltante_no_importado_cierre_sin_conteo'",
    )?;
    let rounded = scalar(
        conn,
        "SELECT COUNT(*) FROM import_changes WHERE rule='redondeo_a_centavos'",
    )?;
    let stock_moves_count = scalar(conn, "SELECT COUNT(*) FROM stock_moves")?;

    Ok(vec![
        ctrl(
            "Generadores guardados",
            non_sys_gens.to_string(),
            actual_gens.to_string(),
            "",
        ),
        ctrl(
            "Faltantes de caja no importados como pérdida",
            inputs.faltantes_count.to_string(),
            actual_faltantes.to_string(),
            "quedan en import_changes",
        ),
        Control {
            name: "Importes redondeados a centavos".into(),
            expected: "informativo".into(),
            actual: rounded.to_string(),
            ok: true,
            detail: "listados en import_changes".into(),
        },
        Control {
            name: "Movimientos de inventario importados".into(),
            expected: "informativo".into(),
            actual: stock_moves_count.to_string(),
            ok: true,
            detail: "derivados de catálogo y ventas".into(),
        },
    ])
}

fn ctrl(name: &str, exp: impl Into<String>, act: impl Into<String>, det: &str) -> Control {
    let expected = exp.into();
    let actual = act.into();
    let ok = expected == actual;
    Control {
        name: name.into(),
        expected,
        actual,
        ok,
        detail: det.into(),
    }
}
