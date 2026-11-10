//! Presupuesto de tiempo de las consultas que abren las pantallas, con un año de ventas.
//! Los límites son holgados (la PC de la tienda es un i5-2400 y estas pruebas corren sin
//! optimizar); sirven para detectar una consulta que se vuelve lenta, no para medir al milisegundo.

use std::sync::Arc;
use std::time::{Duration, Instant};

use pos_core::queries::{
    bootstrap, dashboard, inventory_summary, list_customers, list_products_filtered, list_sales,
    report, Period, StockFilter,
};
use pos_core::seed_year::seed_demo_year;
use pos_core::{FixedClock, Store};

const NOW: i64 = 1_799_928_000_000;

fn medir<T>(nombre: &str, limite: Duration, f: impl FnOnce() -> T) -> T {
    let inicio = Instant::now();
    let out = f();
    let tardo = inicio.elapsed();
    println!("{nombre}: {tardo:?}");
    assert!(
        tardo < limite,
        "{nombre} tardó {tardo:?} (límite {limite:?})"
    );
    out
}

#[test]
fn las_pantallas_abren_rapido_con_un_ano_de_ventas() {
    let clock = Arc::new(FixedClock::new(NOW));
    let mut store = Store::open_memory_with_clock("Demo", clock).unwrap();
    seed_demo_year(&mut store, 365, 1).unwrap();
    let c = &store.conn;
    let dos_s = Duration::from_secs(2);

    medir("arranque (bootstrap)", dos_s, || {
        bootstrap(c, &store.device_id).unwrap()
    });
    medir("catálogo por páginas", dos_s, || {
        list_products_filtered(c, "", false, StockFilter::All, 50, None).unwrap()
    });
    medir("catálogo bajo mínimo", dos_s, || {
        list_products_filtered(c, "", false, StockFilter::Low, 50, None).unwrap()
    });
    medir("totales de inventario", dos_s, || {
        inventory_summary(c).unwrap()
    });
    medir("clientes", dos_s, || list_customers(c, "").unwrap());
    medir("lista de ventas del año", dos_s, || {
        list_sales(c, 0, i64::MAX / 2, 100).unwrap()
    });
    medir("reporte del año", dos_s, || {
        report(c, 0, i64::MAX / 2).unwrap()
    });
    medir("panel del año", dos_s, || {
        dashboard(c, Period::Year, NOW, true).unwrap()
    });
}
