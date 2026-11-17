//! Análisis del negocio (FIX5): ventas, finanzas, productos, inventario y pronóstico, sobre un
//! año y medio de datos demo deterministas.

use std::sync::Arc;

use pos_core::queries::{
    finance_analysis, forecast_analysis, products_analysis, sales_analysis, stock_analysis,
};
use pos_core::seed_year::seed_demo_year;
use pos_core::{FixedClock, Store};

const DAY: i64 = 86_400_000;
/// 2027-01-14 12:00 UTC.
const NOW: i64 = 1_799_928_000_000;
const ALL: (i64, i64) = (0, NOW + DAY);

fn tienda(days: u32) -> Store {
    let clock = Arc::new(FixedClock::new(NOW));
    let mut store = Store::open_memory_with_clock("Demo", clock).unwrap();
    seed_demo_year(&mut store, days, 11).unwrap();
    store
}

fn vacia() -> Store {
    Store::open_memory_with_clock("Vacía", Arc::new(FixedClock::new(NOW))).unwrap()
}

fn numero(store: &Store, sql: &str) -> i64 {
    store.conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn la_suma_de_los_meses_es_lo_vendido_menos_devoluciones() {
    let store = tienda(800);
    let a = sales_analysis(&store.conn, ALL.0, ALL.1, NOW).unwrap();
    let vendido = numero(
        &store,
        "SELECT COALESCE(SUM(total_cents), 0) FROM sales s WHERE status = 'cerrada'
         AND NOT EXISTS (SELECT 1 FROM sale_cancellations c WHERE c.sale_id = s.id)",
    );
    let devuelto = numero(
        &store,
        "SELECT COALESCE(SUM(amount_cents), 0) FROM sale_refunds",
    );
    assert!(a.months.len() > 20, "meses: {}", a.months.len());
    assert_eq!(
        a.months.iter().map(|m| m.cents).sum::<i64>(),
        vendido - devuelto
    );
}

#[test]
fn la_meta_es_lo_vendido_el_mismo_mes_del_ano_anterior_en_meses_completos() {
    let store = tienda(800);
    let a = sales_analysis(&store.conn, ALL.0, ALL.1, NOW).unwrap();
    let meta = a.goal.expect("con dos años hay meta");
    let comparables: Vec<_> = a
        .months
        .iter()
        .filter(|m| m.complete && m.previous_year_cents.is_some_and(|p| p > 0))
        .collect();
    assert_eq!(meta.months, comparables.len());
    assert_eq!(
        meta.goal_cents,
        comparables
            .iter()
            .filter_map(|m| m.previous_year_cents)
            .sum::<i64>()
    );
    assert_eq!(
        meta.actual_cents,
        comparables.iter().map(|m| m.cents).sum::<i64>()
    );
    let esperado = meta.actual_cents as f64 / meta.goal_cents as f64 * 100.0;
    assert!((meta.pct - esperado).abs() < 1e-9);
    let ultimo = a.months.last().unwrap();
    assert!(
        !ultimo.complete,
        "el mes con los últimos datos todavía no termina"
    );
}

#[test]
fn los_bloques_de_doce_meses_son_completos_salvo_el_ultimo() {
    let store = tienda(800);
    let a = sales_analysis(&store.conn, ALL.0, ALL.1, NOW).unwrap();
    assert!(a.years.len() >= 2);
    let (resto, ultimo) = a.years.split_at(a.years.len() - 1);
    assert!(
        resto.iter().all(|y| y.months == 12 && y.complete),
        "{resto:?}"
    );
    assert_eq!(ultimo[0].complete, ultimo[0].months == 12);
    for y in &a.years {
        assert!(y.label.contains(" – "), "{}", y.label);
        assert_eq!(y.avg_ticket_cents, y.cents / y.tickets);
    }
}

#[test]
fn el_mapa_de_calor_y_los_dias_cuadran_con_las_ventas_del_rango() {
    let store = tienda(400);
    let a = sales_analysis(&store.conn, ALL.0, ALL.1, NOW).unwrap();
    let bruto = numero(
        &store,
        "SELECT COALESCE(SUM(total_cents), 0) FROM sales s WHERE status = 'cerrada'
         AND NOT EXISTS (SELECT 1 FROM sale_cancellations c WHERE c.sale_id = s.id)",
    );
    assert_eq!(a.heat.len(), 7 * 24);
    assert_eq!(a.heat.iter().sum::<i64>(), bruto);
    assert_eq!(a.weekdays.len(), 7);
    assert_eq!(a.weekdays[0].name, "Lunes");
    assert!(a.weekdays.iter().all(|d| d.days > 0));
    assert!(a.best_days.len() <= 10);
    assert!(a.best_days.windows(2).all(|p| p[0].cents >= p[1].cents));
    let total_dias: i64 = a.weekdays.iter().map(|d| d.days).sum();
    let q = a.pay_days.expect("hay días con ventas");
    assert_eq!(q.pay_days + q.other_days, total_dias);
}

#[test]
fn el_analisis_respeta_el_rango_pedido() {
    let store = tienda(400);
    let todo = sales_analysis(&store.conn, ALL.0, ALL.1, NOW).unwrap();
    let mes = sales_analysis(&store.conn, NOW - 60 * DAY, NOW - 30 * DAY, NOW).unwrap();
    assert!(mes.heat.iter().sum::<i64>() < todo.heat.iter().sum::<i64>());
    assert!(mes.months.len() <= 3);
}

#[test]
fn la_cascada_de_dinero_cuadra_y_dice_cuanto_costo_conoce() {
    let store = tienda(400);
    let f = finance_analysis(&store.conn, ALL.0, ALL.1, NOW).unwrap();
    let w = &f.waterfall;
    assert_eq!(w.net_sales_cents, w.gross_cents - w.refunds_cents);
    assert_eq!(w.result_cents, w.profit_cents - w.expenses_cents);
    assert_eq!(
        f.expenses.iter().map(|e| e.cents).sum::<i64>(),
        w.expenses_cents
    );
    let cobertura = w.cost_coverage_pct.expect("hay ventas");
    assert!((0.0..=100.0).contains(&cobertura));
    assert!(w.cost_cents + w.profit_cents <= w.net_sales_cents);
    assert!(f.monthly_sales_cents > 0 && f.monthly_sales_cents <= w.net_sales_cents);
    if let (Some(margen), Some(equilibrio)) = (f.margin_pct, f.breakeven_cents) {
        let esperado = f.monthly_expenses_cents as f64 / (margen / 100.0);
        assert!((equilibrio as f64 - esperado).abs() <= 1.0);
    }
}

// R38: un cierre sin conteo no tiene faltante que contar; uno con conteo, sí.
#[test]
fn los_faltantes_salen_de_los_cierres_con_conteo_y_no_de_los_cierres_sin_conteo() {
    let store = vacia();
    for (id, declarado, diferencia) in [
        ("A", Some(1000), -500),
        ("B", Some(2000), 300),
        ("C", None, 0),
    ] {
        store
            .conn
            .execute(
                "INSERT INTO cash_closes (session_id, closed_by, closed_at, declared_cents,
                                          expected_cents, difference_cents, note)
                 VALUES (?1, 'u', ?2, ?3, 0, ?4, '')",
                rusqlite::params![id, NOW - DAY, declarado, diferencia],
            )
            .unwrap();
    }
    let f = finance_analysis(&store.conn, NOW - 2 * DAY, NOW, NOW).unwrap();
    assert_eq!(f.uncounted_closes, 1);
    assert_eq!(f.shortfalls.len(), 1);
    let mes = &f.shortfalls[0];
    assert_eq!(
        (mes.closes, mes.shortfall_cents, mes.surplus_cents),
        (2, 500, 300)
    );
}

#[test]
fn los_productos_que_mas_dejan_estan_ordenados_y_los_pares_se_repiten() {
    let store = tienda(400);
    let p = products_analysis(&store.conn, ALL.0, ALL.1).unwrap();
    assert!(!p.top_profit.is_empty());
    assert!(p
        .top_profit
        .windows(2)
        .all(|x| x[0].profit_cents >= x[1].profit_cents));
    assert!(p
        .top_profit
        .iter()
        .all(|x| x.margin_pct.is_some_and(|m| m <= 100.0)));
    assert!(p.repeats.windows(2).all(|x| x[0].tickets >= x[1].tickets));
    assert!(p
        .repeats
        .iter()
        .all(|x| x.days >= 1 && x.every_days.is_some_and(|d| d >= 1.0)));
    assert!(p
        .pairs
        .iter()
        .all(|x| x.together >= 3 && x.share_of_rarer_pct <= 100.0 && x.first != x.second));
    assert!(p.categories.len() <= 8);
    let cobertura = p.cost_coverage_pct.expect("hay ventas");
    assert!((0.0..=100.0).contains(&cobertura));
}

#[test]
fn el_dinero_parado_suma_los_tramos_viejos_y_la_lista_de_compra_va_de_lo_mas_urgente() {
    let store = tienda(400);
    let s = stock_analysis(&store.conn, NOW).unwrap();
    assert_eq!(s.buckets.len(), 5);
    let con_existencia = numero(
        &store,
        "SELECT COUNT(*) FROM products p WHERE p.active = 1
         AND (SELECT COALESCE(SUM(delta_milli), 0) FROM stock_moves m WHERE m.product_id = p.id) > 0",
    );
    assert_eq!(
        s.buckets.iter().map(|b| b.products).sum::<i64>(),
        con_existencia
    );
    assert_eq!(
        s.parked_total_cents,
        s.buckets[3].cents + s.buckets[4].cents
    );
    assert!(s.parked.len() <= 15);
    assert!(s
        .parked
        .windows(2)
        .all(|p| p[0].value_cents >= p[1].value_cents));
    assert!(s.reorder.len() <= 25);
    assert!(s
        .reorder
        .windows(2)
        .all(|p| p[0].cover_days <= p[1].cover_days));
    assert!(s
        .reorder
        .iter()
        .all(|r| r.daily_milli > 0 && r.suggested_milli % 1000 == 0));
}

#[test]
fn el_pronostico_elige_el_metodo_que_menos_se_equivoco_y_da_un_rango() {
    let store = tienda(800);
    let f = forecast_analysis(&store.conn, NOW).unwrap();
    assert_eq!(f.months.len(), 12);
    assert!(f
        .months
        .iter()
        .all(|m| m.low_cents <= m.cents && m.cents <= m.high_cents));
    let elegidos: Vec<_> = f.backtest.iter().filter(|b| b.chosen).collect();
    assert_eq!(elegidos.len(), 1);
    let mejor = f
        .backtest
        .iter()
        .map(|b| b.error_pct)
        .fold(f64::MAX, f64::min);
    assert_eq!(elegidos[0].error_pct, mejor);
    assert_eq!(f.method.as_deref(), Some(elegidos[0].method.as_str()));
    assert!(f.history.len() <= 24);
    assert!(!f.notes.is_empty());
}

#[test]
fn con_poca_historia_no_se_pronostica_y_se_dice_por_que() {
    let store = tienda(150);
    let f = forecast_analysis(&store.conn, NOW).unwrap();
    assert!(f.months.is_empty() && f.method.is_none());
    assert!(
        f.notes.iter().any(|n| n.contains("al menos 15 meses")),
        "{:?}",
        f.notes
    );
}

#[test]
fn una_tienda_sin_ventas_responde_vacio_y_sin_errores() {
    let store = vacia();
    let a = sales_analysis(&store.conn, ALL.0, ALL.1, NOW).unwrap();
    assert!(
        a.data_until.is_none() && a.months.is_empty() && a.goal.is_none() && a.best_days.is_empty()
    );
    assert!(a.pay_days.is_none());
    let f = finance_analysis(&store.conn, ALL.0, ALL.1, NOW).unwrap();
    assert_eq!(f.waterfall.net_sales_cents, 0);
    assert!(f.breakeven_cents.is_none());
    assert!(products_analysis(&store.conn, ALL.0, ALL.1)
        .unwrap()
        .top_profit
        .is_empty());
    let s = stock_analysis(&store.conn, NOW).unwrap();
    assert!(s.as_of.is_none() && s.reorder.is_empty());
    assert!(forecast_analysis(&store.conn, NOW)
        .unwrap()
        .months
        .is_empty());
}
