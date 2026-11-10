//! Datos demo de un año (T2.13 / T7.7, R54): deterministas y completos.

use pos_core::queries::{all_insights, dashboard, season_profile, Period};
use pos_core::seed_year::seed_demo_year;
use pos_core::{FixedClock, Store};
use std::sync::Arc;

const NOW: i64 = 1_799_928_000_000;

fn tienda(days: u32, seed: u64) -> (Store, pos_core::seed_year::DemoYearSummary) {
    let clock = Arc::new(FixedClock::new(NOW));
    let mut store = Store::open_memory_with_clock("Demo", clock).unwrap();
    let resumen = seed_demo_year(&mut store, days, seed).unwrap();
    (store, resumen)
}

#[test]
fn la_misma_semilla_produce_exactamente_los_mismos_datos() {
    let (a, ra) = tienda(40, 7);
    let (b, rb) = tienda(40, 7);
    assert_eq!(ra, rb);
    // Los ids son uuid aleatorios, así que se compara lo que importa: los importes.
    let total = |s: &Store| {
        dashboard(&s.conn, Period::Year, NOW, true)
            .unwrap()
            .revenue
            .value
    };
    assert_eq!(total(&a), total(&b));
    let (c, _) = tienda(40, 8);
    assert_ne!(total(&a), total(&c));
}

#[test]
fn un_ano_genera_ventas_resurtidos_gastos_y_alimenta_las_pantallas() {
    let (store, r) = tienda(365, 1);
    assert!(r.sales > 2000, "ventas: {}", r.sales);
    assert!(r.restocks > 24);
    assert!(r.expenses >= 12);

    let d = dashboard(&store.conn, Period::Year, NOW, true).unwrap();
    assert!(d.revenue.value > 0);
    assert!(d.profit.is_some());
    let perfil = season_profile(&store.conn, NOW).unwrap();
    assert!(perfil.complete_months >= 11);
    assert!(all_insights(&store.conn, 30, NOW).is_ok());
}

#[test]
fn el_reloj_del_almacen_se_restaura_al_terminar() {
    let (store, _) = tienda(10, 3);
    assert_eq!(store.clock.now_ms(), NOW);
}

#[test]
fn el_ano_demo_incluye_fiados_con_abonos_algunos_liquidados_y_devoluciones() {
    let (store, r) = tienda(365, 1);
    assert!(r.credits > 20, "fiados: {}", r.credits);
    assert!(r.credit_payments > 10, "abonos: {}", r.credit_payments);
    assert!(r.refunds > 5, "devoluciones: {}", r.refunds);

    let creditos = pos_core::queries::list_credits(&store.conn, None, NOW).unwrap();
    let pagado = |c: &serde_json::Value| c["pendingCents"].as_i64() == Some(0);
    assert!(creditos.iter().any(pagado), "debe haber fiados liquidados");
    assert!(
        creditos.iter().any(|c| !pagado(c)),
        "debe haber clientes que aún deben"
    );
    let devueltas: i64 = store
        .conn
        .query_row("SELECT COUNT(*) FROM sale_refunds", [], |r| r.get(0))
        .unwrap();
    assert_eq!(devueltas as usize, r.refunds);
}
