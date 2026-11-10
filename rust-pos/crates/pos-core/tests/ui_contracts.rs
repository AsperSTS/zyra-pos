//! Contrato entre las consultas (JSON armado a mano) y los tipos que ts-rs genera para la UI
//! (`src/bindings`). Si una consulta cambia de forma, esta prueba falla antes de que la
//! pantalla se quede en blanco.

use pos_core::auth::{Actor, Role};
use pos_core::dto::{CashStatus, Customer, Product, Report, SaleDetail, SaleSummary};
use pos_core::ops::{
    create_sale, open_cash, upsert_customer, upsert_product, CustomerInput, PaymentPartInput,
    ProductInput, SaleInput, SaleItemInput,
};
use pos_core::queries;
use pos_core::Store;
use serde::de::DeserializeOwned;
use serde_json::Value;

fn owner() -> Actor {
    let now = pos_core::now_ms();
    Actor::new("usr-owner", "Dueño", Role::Owner, now).with_step_up(now)
}

fn parse<T: DeserializeOwned>(what: &str, value: Value) -> T {
    serde_json::from_value(value)
        .unwrap_or_else(|e| panic!("{what} no cumple el tipo de la UI: {e}"))
}

/// Tienda con un producto, un cliente, caja abierta, una venta en efectivo y una a fiado.
fn tienda() -> (Store, String) {
    let mut store = Store::open_memory("Tienda").unwrap();
    let actor = owner();
    let product = upsert_product(
        &actor,
        &mut store,
        ProductInput {
            name: "Refresco".into(),
            category: Some("Bebidas".into()),
            price_cents: 2_200,
            cost_cents: Some(1_500),
            initial_stock_milli: Some(10_000),
            ..ProductInput::default()
        },
    )
    .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let customer = upsert_customer(
        &actor,
        &mut store,
        CustomerInput {
            name: "Cliente".into(),
            ..CustomerInput::default()
        },
    )
    .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    open_cash(&actor, &mut store, 50_000, "Apertura").unwrap();
    let mut sale_id = String::new();
    for (method, customer_id) in [("efectivo", None), ("fiado", Some(customer))] {
        let amount = if method == "efectivo" { 5_000 } else { 2_200 };
        let r = create_sale(
            &actor,
            &mut store,
            SaleInput {
                items: vec![SaleItemInput {
                    product_id: Some(product.clone()),
                    qty_milli: 1000,
                    unit_price_cents: 2_200,
                    ..SaleItemInput::default()
                }],
                payment_method: method.into(),
                paid_cents: amount,
                payments: Some(vec![PaymentPartInput {
                    method: method.into(),
                    amount_cents: amount,
                    reference: None,
                }]),
                customer_id,
                ..SaleInput::default()
            },
        )
        .unwrap();
        if sale_id.is_empty() {
            sale_id = r["id"].as_str().unwrap().to_string();
        }
    }
    (store, sale_id)
}

#[test]
fn las_consultas_de_las_pantallas_cumplen_los_tipos_de_la_ui() {
    let (store, sale_id) = tienda();
    let c = &store.conn;

    let products: Vec<Product> = parse(
        "list_products",
        Value::from(queries::list_products(c, "", false, 50).unwrap()),
    );
    assert_eq!(products.len(), 1);
    let customers: Vec<Customer> = parse(
        "list_customers",
        Value::from(queries::list_customers(c, "").unwrap()),
    );
    assert_eq!(customers.len(), 1);
    let sales: Vec<SaleSummary> = parse(
        "list_sales",
        Value::from(queries::list_sales(c, 0, i64::MAX / 2, 20).unwrap()),
    );
    assert_eq!(sales.len(), 2);
    let _: SaleDetail = parse("get_sale", queries::get_sale(c, &sale_id).unwrap().unwrap());
    let _: Report = parse("report", queries::report(c, 0, i64::MAX / 2).unwrap());

    // `CashStatus` es `untagged` y la variante cerrada acepta cualquier JSON con `open`; la
    // abierta se valida con su forma exacta (la que lee CashScreen).
    let raw = queries::cash_status(c, &store.device_id).unwrap();
    let _: CashStatus = parse("cash_status", raw.clone());
    let open: OpenCash = parse("cash_status abierta", raw);
    assert!(open.open);
    assert_eq!(open.session.opening_cents, 50_000);
    assert_eq!(open.sales_count, 1);
    // Venta en efectivo de 22.00 pagada con 50.00: entran 22.00.
    assert_eq!(open.expected_cents, 50_000 + 2_200);
    let _ = (
        open.cash_sales_cents,
        open.moves_in_cents,
        open.moves_out_cents,
        open.moves,
    );
}

#[derive(serde::Deserialize)]
struct OpenCash {
    open: bool,
    session: pos_core::dto::CashSession,
    cash_sales_cents: i64,
    moves_in_cents: i64,
    moves_out_cents: i64,
    expected_cents: i64,
    sales_count: i64,
    moves: Vec<pos_core::dto::CashMove>,
}

// R31–R34a: `src/api.ts` (`RawSaleForReturn`) lee estas claves de la venta para devolución
#[test]
fn la_venta_para_devolucion_trae_las_claves_que_lee_la_ui() {
    let (store, sale_id) = tienda();
    let v = queries::sale_for_return(&store.conn, &sale_id).unwrap();
    for key in [
        "saleId",
        "folio",
        "createdAt",
        "totalCents",
        "paymentMethod",
        "customerName",
        "refundedTotalCents",
        "lines",
    ] {
        assert!(v.get(key).is_some(), "falta {key}");
    }
    let line = &v["lines"][0];
    for key in [
        "saleItemId",
        "name",
        "qtyMilli",
        "availableQtyMilli",
        "unitPriceCents",
        "paidCents",
        "availableAmountCents",
    ] {
        assert!(line.get(key).is_some(), "falta lines[].{key}");
    }
}

// La UI nunca debe mostrar un identificador interno como nombre de equipo
#[test]
fn el_nombre_de_equipo_es_legible_para_propio_emparejado_y_desconocido() {
    let (store, _) = tienda();
    let c = &store.conn;
    c.execute(
        "INSERT INTO peers (device_id, name, address, last_seen, last_result, secret)
         VALUES ('dev-ajeno', 'Caja del fondo', '192.168.1.9:47821', NULL, '', '')",
        [],
    )
    .unwrap();

    assert_eq!(
        queries::device_label(c, &store.device_id).unwrap(),
        store.device_name
    );
    assert_eq!(
        queries::device_label(c, "dev-ajeno").unwrap(),
        "Caja del fondo"
    );
    assert_eq!(
        queries::device_label(c, "dev-desconocido").unwrap(),
        "Equipo desconocido"
    );

    let combined = queries::combined_cash_status(c).unwrap();
    assert_eq!(
        combined["boxes"][0]["device_name"],
        store.device_name.as_str()
    );
}

// El motivo de los movimientos automáticos de caja nunca enseña un id interno
#[test]
fn los_movimientos_de_caja_por_abono_muestran_el_nombre_del_cliente() {
    let (mut store, _) = tienda();
    let actor = owner();
    let customer_id: String = store
        .conn
        .query_row("SELECT id FROM customers LIMIT 1", [], |r| r.get(0))
        .unwrap();
    let name: String = store
        .conn
        .query_row(
            "SELECT name FROM customers WHERE id = ?1",
            [&customer_id],
            |r| r.get(0),
        )
        .unwrap();
    pos_core::ops::add_payment(&actor, &mut store, &customer_id, 500, "efectivo", "").unwrap();

    let st = queries::cash_status(&store.conn, &store.device_id).unwrap();
    let reasons: Vec<&str> = st["moves"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["reason"].as_str().unwrap())
        .collect();
    assert!(
        reasons.contains(&format!("Abono de {name}").as_str()),
        "motivos: {reasons:?}"
    );
    assert!(reasons.iter().all(|r| !r.contains(&customer_id)));
}
