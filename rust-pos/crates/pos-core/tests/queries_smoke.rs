//! Humo de consultas: ninguna consulta que la app hace al abrir puede fallar, sin importar el
//! estado de los datos (base vacía, solo catálogo y clientes, o un año completo de operación).

use pos_core::auth::{Actor, Role};
use pos_core::ops::{upsert_customer, upsert_product, CustomerInput, ProductInput};
use pos_core::queries::{self, Period};
use pos_core::seed_year::seed_demo_year;
use pos_core::{FixedClock, Store};
use std::sync::Arc;

const NOW: i64 = 1_799_928_000_000;

fn consultar_todo(store: &Store) {
    let c = &store.conn;
    let ctx = |nombre: &str, r: pos_core::Result<()>| {
        if let Err(e) = r {
            panic!("la consulta '{nombre}' falló: {e}");
        }
    };
    ctx(
        "bootstrap",
        queries::bootstrap(c, &store.device_id).map(|_| ()),
    );
    ctx(
        "report",
        queries::report(c, 0, NOW + 86_400_000).map(|_| ()),
    );
    for p in [Period::Today, Period::Week, Period::Month, Period::Year] {
        ctx("dashboard", queries::dashboard(c, p, NOW, true).map(|_| ()));
    }
    ctx("insights", queries::all_insights(c, 30, NOW).map(|_| ()));
    ctx("temporadas", queries::season_profile(c, NOW).map(|_| ()));
    ctx("credits", queries::list_credits(c, None, NOW).map(|_| ()));
    ctx("credit_totals", queries::credit_totals(c, NOW).map(|_| ()));
    ctx("credit_aging", queries::credit_aging(c, NOW).map(|_| ()));
    ctx("loans", queries::list_loans(c, None, NOW).map(|_| ()));
    ctx("loan_totals", queries::loan_totals(c, NOW).map(|_| ()));
    ctx(
        "orders",
        queries::list_orders(c, None, None, 100).map(|_| ()),
    );
    ctx("promociones", queries::list_promotions(c, NOW).map(|_| ()));
    ctx(
        "gastos",
        queries::list_expenses(c, None, None, None, 100).map(|_| ()),
    );
    ctx("caja", queries::combined_cash_status(c).map(|_| ()));
    ctx("devoluciones", queries::list_refunds(c, 100).map(|_| ()));
    ctx(
        "movimientos",
        queries::list_stock_moves(c, None, 100).map(|_| ()),
    );
    ctx(
        "cambios de precio",
        queries::list_price_changes(c, None, 100).map(|_| ()),
    );
    ctx(
        "precios programados",
        queries::list_pending_price_schedules(c).map(|_| ()),
    );
    ctx("ajustes", queries::get_all_settings(c).map(|_| ()));
    ctx("usuarios", queries::list_users(c).map(|_| ()));
    for cliente in queries::list_customers(c, "").unwrap_or_default() {
        let id = cliente["id"].as_str().unwrap_or_default();
        ctx(
            "estado de cuenta",
            queries::customer_statement(c, id).map(|_| ()),
        );
    }
}

fn dueno(now: i64) -> Actor {
    Actor::new("usr-dueno", "Dueño", Role::Owner, now).with_step_up(now)
}

#[test]
fn una_base_vacia_responde_todas_las_consultas() {
    consultar_todo(&Store::open_memory("Vacia").unwrap());
}

#[test]
fn clientes_y_productos_sin_movimientos_responden_todas_las_consultas() {
    let mut store = Store::open_memory("Sin movimientos").unwrap();
    let now = pos_core::now_ms();
    for i in 0..3 {
        upsert_customer(
            &dueno(now),
            &mut store,
            CustomerInput {
                name: format!("Cliente {i}"),
                phone: Some(format!("555000{i}")),
                ..CustomerInput::default()
            },
        )
        .unwrap();
        upsert_product(
            &dueno(now),
            &mut store,
            ProductInput {
                name: format!("Producto {i}"),
                price_cents: 1000,
                ..ProductInput::default()
            },
        )
        .unwrap();
    }
    consultar_todo(&store);
}

#[test]
fn un_ano_de_operacion_responde_todas_las_consultas() {
    let clock = Arc::new(FixedClock::new(NOW));
    let mut store = Store::open_memory_with_clock("Demo", clock).unwrap();
    seed_demo_year(&mut store, 365, 5).unwrap();
    consultar_todo(&store);
}
