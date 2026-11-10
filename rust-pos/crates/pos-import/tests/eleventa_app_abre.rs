//! Tras importar el `PDVDATA.FDB` real, toda consulta que la app hace al abrir debe responder.
//! `#[ignore]` (R72): solo imprime conteos. Se corre con:
//! `ELEVENTA_FDB=<ruta> cargo test -p pos-import --test eleventa_app_abre -- --ignored --nocapture`

use pos_core::queries::{self, Period};
use pos_core::Store;
use pos_import::eleventa::import_eleventa;

#[test]
#[ignore = "requiere ELEVENTA_FDB con el PDVDATA.FDB real"]
fn la_app_abre_y_consulta_todo_tras_importar_eleventa() {
    let path = std::env::var("ELEVENTA_FDB").unwrap_or_else(|_| panic!("define ELEVENTA_FDB"));
    let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let target = tmp.path().join("importada.sqlite");
    import_eleventa(&path, &target, None::<&std::path::Path>)
        .unwrap_or_else(|e| panic!("importar: {e}"));

    let store = Store::open(&target, "Tienda").unwrap_or_else(|e| panic!("abrir: {e}"));
    let c = &store.conn;
    let now = pos_core::now_ms();
    let ok = |name: &str, n: usize| println!("OK {name}: {n}");

    let boot = queries::bootstrap(c, &store.device_id).unwrap_or_else(|e| panic!("bootstrap: {e}"));
    ok(
        "bootstrap.customers",
        boot["customers"].as_array().map_or(0, Vec::len),
    );
    ok(
        "bootstrap.products",
        boot["products"].as_array().map_or(0, Vec::len),
    );
    let r = queries::report(c, 0, now + 86_400_000).unwrap_or_else(|e| panic!("report: {e}"));
    ok(
        "report.tickets",
        r["tickets"].as_u64().unwrap_or(0) as usize,
    );
    for p in [Period::Today, Period::Week, Period::Month, Period::Year] {
        queries::dashboard(c, p, now, true).unwrap_or_else(|e| panic!("dashboard {p:?}: {e}"));
    }
    ok("dashboard", 4);
    let ins = queries::all_insights(c, 30, now).unwrap_or_else(|e| panic!("insights: {e}"));
    ok("insights", ins.len());
    let seasons = queries::season_profile(c, now).unwrap_or_else(|e| panic!("temporadas: {e}"));
    ok("temporadas.meses_completos", seasons.complete_months);
    ok(
        "credits",
        queries::list_credits(c, None, now)
            .unwrap_or_else(|e| panic!("credits: {e}"))
            .len(),
    );
    queries::credit_totals(c, now).unwrap_or_else(|e| panic!("credit_totals: {e}"));
    ok(
        "loans",
        queries::list_loans(c, None, now)
            .unwrap_or_else(|e| panic!("loans: {e}"))
            .len(),
    );
    queries::loan_totals(c, now).unwrap_or_else(|e| panic!("loan_totals: {e}"));
    ok(
        "orders",
        queries::list_orders(c, None, None, 100)
            .unwrap_or_else(|e| panic!("orders: {e}"))
            .len(),
    );
    ok(
        "promotions",
        queries::list_promotions(c, now)
            .unwrap_or_else(|e| panic!("promos: {e}"))
            .len(),
    );
    ok(
        "expenses",
        queries::list_expenses(c, None, None, None, 100)
            .unwrap_or_else(|e| panic!("gastos: {e}"))
            .len(),
    );
    queries::combined_cash_status(c).unwrap_or_else(|e| panic!("caja: {e}"));
    store
        .state_hash()
        .unwrap_or_else(|e| panic!("state_hash: {e}"));
    println!("OK state_hash");
}
