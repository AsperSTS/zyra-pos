//! Flujo de punta a punta sobre los datos de Eleventa (FIX4): importa el `PDVDATA.FDB`, mide las
//! consultas de cada pantalla y ejecuta un día de trabajo (ventas, pago mixto, fiado, abono,
//! devolución, cancelación, corte) comprobando que la caja cuadra al centavo.
//!
//! Marcada `#[ignore]` (R72): solo imprime conteos, totales y tiempos, nunca filas.
//! Se corre con `scripts/probar-eleventa.sh`.

use std::time::Instant;

use pos_core::auth::Actor;
use pos_core::money::Cents;
use pos_core::ops::{
    self, CreditPaymentInput, CustomerInput, PaymentPartInput, RefundItemInput,
    RegisterRefundInput, SaleInput, SaleItemInput,
};
use pos_core::queries::{self, Period};
use pos_core::Store;
use pos_import::eleventa::import_eleventa_with;
use serde_json::Value;

#[derive(Default)]
struct PerfTracker {
    slow: Vec<String>,
    severe: Vec<String>,
}

impl PerfTracker {
    fn timed<T>(&mut self, label: &str, limit_ms: f64, f: impl FnOnce() -> T) -> T {
        let start = Instant::now();
        let out = f();
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        let verdict = if ms <= limit_ms {
            "ok"
        } else {
            let msg = format!("{label}: {ms:.1} ms (límite {limit_ms:.0} ms)");
            if ms > limit_ms * 3.0 {
                self.severe.push(msg.clone());
            }
            self.slow.push(msg);
            "LENTO"
        };
        println!("FLUJO tiempo {label}: {ms:.1} ms (límite {limit_ms:.0}) {verdict}");
        out
    }

    fn assert_ok(&self) {
        assert!(
            self.severe.is_empty(),
            "regresión severa de rendimiento (>3x límite): {:?}",
            self.severe
        );
        if std::env::var("ZYRA_STRICT_PERF").as_deref() == Ok("1") {
            assert!(
                self.slow.is_empty(),
                "consultas fuera de presupuesto (ZYRA_STRICT_PERF=1): {:?}",
                self.slow
            );
        }
    }
}

fn count(store: &Store, sql: &str) -> i64 {
    store.conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

fn expected(store: &Store) -> i64 {
    let status = queries::cash_status(&store.conn, &store.device_id).unwrap();
    status["expected_cents"].as_i64().unwrap()
}

/// Tres productos activos con precio y existencia, los más vendidos de la historia.
fn best_sellers(store: &Store) -> Vec<(String, i64)> {
    let mut stmt = store
        .conn
        .prepare(
            "SELECT p.id, p.price_cents FROM products p
             WHERE p.active = 1 AND p.price_cents > 0 AND p.unit IN ('PZA', 'PIEZA')
             ORDER BY (SELECT COUNT(*) FROM sale_items i WHERE i.product_id = p.id) DESC, p.id
             LIMIT 3",
        )
        .unwrap();
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    rows.map(Result::unwrap).collect()
}

fn item(product: &(String, i64), qty_milli: i64) -> SaleItemInput {
    SaleItemInput {
        product_id: Some(product.0.clone()),
        qty_milli,
        unit_price_cents: product.1,
        ..SaleItemInput::default()
    }
}

fn sell(
    store: &mut Store,
    items: Vec<SaleItemInput>,
    parts: Vec<(&str, i64)>,
    customer: Option<&str>,
) -> Value {
    ops::create_sale(
        &Actor::system(),
        store,
        SaleInput {
            items,
            payment_method: parts[0].0.to_string(),
            payments: Some(
                parts
                    .into_iter()
                    .map(|(method, amount_cents)| PaymentPartInput {
                        method: method.into(),
                        amount_cents,
                        reference: None,
                    })
                    .collect(),
            ),
            customer_id: customer.map(String::from),
            ..SaleInput::default()
        },
    )
    .unwrap()
}

/// Consultas que pinta cada pantalla, con el límite que mantiene fluida la PC de la tienda.
fn medir_pantallas(store: &Store, perf: &mut PerfTracker) {
    let now = store.clock.now_ms();
    let dev = store.device_id.clone();
    perf.timed("arranque (bootstrap)", 150.0, || {
        queries::bootstrap(&store.conn, &dev).unwrap()
    });
    perf.timed("buscar producto", 30.0, || {
        queries::list_products(&store.conn, "car", false, 8).unwrap()
    });
    perf.timed("inventario 500", 120.0, || {
        queries::list_products(&store.conn, "", false, 500).unwrap()
    });
    perf.timed("resumen de inventario", 60.0, || {
        queries::inventory_summary(&store.conn).unwrap()
    });
    perf.timed("reporte de toda la historia", 250.0, || {
        queries::report(&store.conn, 0, now).unwrap()
    });
    perf.timed("ventas recientes", 60.0, || {
        queries::list_sales(&store.conn, 0, now, 100).unwrap()
    });
    perf.timed("análisis 30 días", 300.0, || {
        queries::all_insights(&store.conn, 30, now).unwrap()
    });
    let months = perf.timed("meses con ventas", 60.0, || {
        queries::sales_months(&store.conn).unwrap()
    });
    println!("FLUJO meses con ventas: {}", months.len());
    let last_sale: i64 = count(store, "SELECT COALESCE(MAX(created_at), 0) FROM sales");
    let panel = perf.timed("panel del último mes con ventas", 250.0, || {
        queries::dashboard(&store.conn, Period::Month, last_sale, true).unwrap()
    });
    println!("FLUJO panel último mes: tickets {}", panel.tickets.value);
}

/// Un día de trabajo; devuelve el efectivo que debe quedar en caja según lo cobrado.
fn dia_de_trabajo(store: &mut Store) {
    let actor = Actor::system();
    // R38: el importador ya cerró sin conteo el turno que Eleventa dejó abierto.
    assert!(
        ops::cash::open_session(store).unwrap().is_none(),
        "la importación dejó un turno abierto"
    );
    let uncounted = count(
        store,
        "SELECT COUNT(*) FROM cash_closes WHERE declared_cents IS NULL",
    );
    println!("FLUJO turnos importados cerrados sin conteo: {uncounted}");
    if let Err(e) = ops::open_cash(&actor, store, 50_000, "Fondo") {
        panic!("no se pudo abrir caja: {e}");
    }
    let products = best_sellers(store);
    assert_eq!(products.len(), 3, "se esperaban 3 productos vendibles");
    let (a, b, c) = (&products[0], &products[1], &products[2]);

    // 1. Venta en efectivo con cambio.
    let total_1 = a.1 * 2 + b.1;
    let v1 = sell(
        store,
        vec![item(a, 2000), item(b, 1000)],
        vec![("efectivo", total_1 + 5_000)],
        None,
    );
    assert_eq!(v1["total_cents"], total_1);
    assert_eq!(v1["change_cents"], 5_000);
    // 2. Venta mixta: mitad tarjeta, resto efectivo exacto.
    let card = c.1 / 2;
    let v2 = sell(
        store,
        vec![item(c, 1000)],
        vec![("tarjeta", card), ("efectivo", c.1 - card)],
        None,
    );
    assert_eq!(v2["change_cents"], 0);
    // 3. Venta a fiado y abono en efectivo de la mitad.
    let customer = ops::upsert_customer(
        &actor,
        store,
        CustomerInput {
            id: None,
            name: "CLIENTE DE PRUEBA".into(),
            phone: None,
            note: None,
            tax_id: None,
            tax_name: None,
            tax_zip: None,
            tax_regime: None,
        },
    )
    .unwrap();
    let cid = customer["id"].as_str().unwrap().to_string();
    sell(store, vec![item(a, 1000)], vec![("fiado", a.1)], Some(&cid));
    let credits = queries::list_credits(&store.conn, Some(&cid), store.clock.now_ms()).unwrap();
    assert_eq!(credits[0]["pendingCents"], a.1);
    let abono = a.1 / 2;
    ops::add_credit_payment(
        &actor,
        store,
        CreditPaymentInput {
            credit_id: credits[0]["creditId"].as_str().unwrap().into(),
            amount_cents: abono,
            method: Some("efectivo".into()),
            note: None,
        },
    )
    .unwrap();
    // 4. Devolución de una pieza de la venta 1 y cancelación de la venta 2.
    let sale_1 = queries::sale_for_return(&store.conn, v1["id"].as_str().unwrap()).unwrap();
    let line = sale_1["lines"][0]["saleItemId"]
        .as_str()
        .unwrap()
        .to_string();
    let refund = ops::register_refund(
        &actor,
        store,
        RegisterRefundInput {
            sale_id: v1["id"].as_str().unwrap().into(),
            items: vec![RefundItemInput {
                sale_item_id: line,
                qty_milli: 1000,
                restock: true,
            }],
            reason: String::new(),
            reason_code: None,
            method: None,
        },
    )
    .unwrap();
    assert_eq!(refund["cashCents"], a.1);
    ops::cancel_sale(
        &actor,
        store,
        v2["id"].as_str().unwrap(),
        "Prueba de cancelación",
    )
    .unwrap();

    // R36: fondo + efectivo de ventas vigentes + abono − devolución en efectivo.
    let should_be = 50_000 + total_1 + abono - a.1;
    assert_eq!(expected(store), should_be, "la caja no cuadra");
    let close = ops::close_cash(&actor, store, Some(Cents(should_be)), "").unwrap();
    assert_eq!(close["difference_cents"], 0);
    println!("FLUJO día de trabajo: 3 ventas, 1 abono, 1 devolución, 1 cancelación; caja cuadra con diferencia 0");
}

#[test]
#[ignore = "requiere ELEVENTA_FDB con el PDVDATA.FDB real"]
fn un_dia_de_trabajo_sobre_los_datos_de_eleventa_cuadra_y_responde_rapido() {
    let fdb = std::env::var("ELEVENTA_FDB").expect("define ELEVENTA_FDB con la ruta a PDVDATA.FDB");
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("pos.db");
    let mut perf = PerfTracker::default();
    let report = perf.timed("importación completa", 60_000.0, || {
        import_eleventa_with(&fdb, &target, None::<&std::path::Path>, true, |_, _| {}).unwrap()
    });
    let failed = report.controls.iter().filter(|c| !c.ok).count();
    println!(
        "FLUJO controles de conciliación: {} de {} en verde",
        report.controls.len() - failed,
        report.controls.len()
    );
    assert_eq!(failed, 0, "hay controles de conciliación en rojo");

    let mut store = Store::open(&target, "Zyra").unwrap();
    println!(
        "FLUJO importado: productos {} · ventas {} · eventos {}",
        count(&store, "SELECT COUNT(*) FROM products"),
        count(&store, "SELECT COUNT(*) FROM sales"),
        count(&store, "SELECT COUNT(*) FROM events"),
    );
    medir_pantallas(&store, &mut perf);

    // O6: medir verificación de PIN al iniciar sesión (R59).
    ops::setup_initial_owner(&mut store, "ENCARGADO", Some("encargado"), "4827").unwrap();
    let dev = store.device_id.clone();
    perf.timed("verificar PIN (login)", 250.0, || {
        ops::login(&mut store, "encargado", "4827", &dev).unwrap()
    });

    dia_de_trabajo(&mut store);

    // R51: el estado se reconstruye idéntico desde el log.
    let before = store.state_hash().unwrap();
    perf.timed("reconstruir todo desde el log", 20_000.0, || {
        store.rebuild().unwrap()
    });
    assert_eq!(
        store.state_hash().unwrap(),
        before,
        "reconstruir cambió el estado"
    );
    println!("FLUJO reconstrucción: estado idéntico");
    perf.assert_ok();
}
