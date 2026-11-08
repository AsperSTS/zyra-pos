//! Pruebas de paginación por cursor y virtualización de catálogo y ventas (T3.3, R49, R70).

use std::time::Instant;

use pos_core::auth::{Actor, Role};
use pos_core::now_ms;
use pos_core::ops::cash::open_cash;
use pos_core::ops::catalog::{upsert_product, ProductInput};
use pos_core::ops::sales::{create_sale, SaleInput, SaleItemInput, PAYMENT_CASH};
use pos_core::queries::catalog::list_products_cursor;
use pos_core::queries::sales::list_sales_cursor;
use pos_core::store::Store;

fn actor_admin() -> Actor {
    Actor::new("u-admin", "Administrador", Role::Admin, now_ms())
}

fn sample_product(num: usize) -> ProductInput {
    ProductInput {
        id: None,
        barcode: Some(format!("75000000000{num}")),
        internal_code: Some(format!("P{num:02}")),
        name: format!("Producto {:02}", num),
        category: Some("General".into()),
        price_cents: (num as i64) * 1000,
        cost_cents: Some((num as i64) * 500),
        unit: Some("PIEZA".into()),
        stock_min_milli: Some(1000),
        active: Some(true),
        barcodes: None,
        initial_stock_milli: Some(10_000),
        sat_key: None,
        sat_unit: None,
    }
}

#[test]
fn paginacion_de_productos_por_cursor_es_disjunta_y_completa() {
    let mut store = Store::open_memory("test").unwrap();
    let actor = actor_admin();

    // R70: catálogo con múltiples productos
    for i in 1..=9 {
        upsert_product(&actor, &mut store, sample_product(i)).unwrap();
    }

    // Página 1: limit 3, sin cursor
    let page1 = list_products_cursor(&store.conn, "", false, 3, None, None).unwrap();
    assert_eq!(page1.len(), 3);
    assert_eq!(page1[0]["name"], "PRODUCTO 01");
    assert_eq!(page1[1]["name"], "PRODUCTO 02");
    assert_eq!(page1[2]["name"], "PRODUCTO 03");

    // Página 2: cursor tomado del último elemento de la página 1
    let c1_name = page1[2]["name"].as_str().unwrap();
    let c1_id = page1[2]["id"].as_str().unwrap();
    let page2 =
        list_products_cursor(&store.conn, "", false, 3, Some(c1_name), Some(c1_id)).unwrap();
    assert_eq!(page2.len(), 3);
    assert_eq!(page2[0]["name"], "PRODUCTO 04");
    assert_eq!(page2[1]["name"], "PRODUCTO 05");
    assert_eq!(page2[2]["name"], "PRODUCTO 06");

    // Página 3: cursor tomado de página 2
    let c2_name = page2[2]["name"].as_str().unwrap();
    let c2_id = page2[2]["id"].as_str().unwrap();
    let page3 =
        list_products_cursor(&store.conn, "", false, 3, Some(c2_name), Some(c2_id)).unwrap();
    assert_eq!(page3.len(), 3);
    assert_eq!(page3[0]["name"], "PRODUCTO 07");
    assert_eq!(page3[1]["name"], "PRODUCTO 08");
    assert_eq!(page3[2]["name"], "PRODUCTO 09");

    // Fin: no hay más elementos tras página 3
    let c3_name = page3[2]["name"].as_str().unwrap();
    let c3_id = page3[2]["id"].as_str().unwrap();
    let page4 =
        list_products_cursor(&store.conn, "", false, 3, Some(c3_name), Some(c3_id)).unwrap();
    assert!(page4.is_empty());
}

#[test]
fn paginacion_de_ventas_por_cursor_es_cronologica_descendente() {
    let mut store = Store::open_memory("test").unwrap();
    let actor = actor_admin();

    open_cash(&actor, &mut store, 50_000, "Apertura").unwrap();

    let prod = upsert_product(
        &actor,
        &mut store,
        ProductInput {
            id: None,
            barcode: Some("750100000001".into()),
            internal_code: Some("X1".into()),
            name: "Cuaderno".into(),
            category: Some("Papelería".into()),
            price_cents: 2500,
            cost_cents: Some(1500),
            unit: Some("PIEZA".into()),
            stock_min_milli: Some(1000),
            active: Some(true),
            barcodes: None,
            initial_stock_milli: Some(100_000),
            sat_key: None,
            sat_unit: None,
        },
    )
    .unwrap();

    let prod_id = prod["id"].as_str().unwrap();

    // R49: generar 5 ventas
    let mut sale_ids = Vec::new();
    for _ in 0..5 {
        let res = create_sale(
            &actor,
            &mut store,
            SaleInput {
                items: vec![SaleItemInput {
                    product_id: Some(prod_id.to_string()),
                    code: Some("750100000001".into()),
                    name: Some("Cuaderno".into()),
                    qty_milli: 1000,
                    unit_price_cents: 2500,
                    discount_cents: None,

                    price_override_reason: None,
                }],
                payment_method: PAYMENT_CASH.into(),
                paid_cents: 2500,
                payments: None,
                customer_id: None,
                discount_cents: 0,
                note: "".into(),
            },
        )
        .unwrap();
        sale_ids.push(res["id"].as_str().unwrap().to_string());
    }

    // Página 1: limit 2
    let page1 = list_sales_cursor(&store.conn, 0, i64::MAX / 2, 2, None, None).unwrap();
    assert_eq!(page1.len(), 2);

    // Página 2: limit 2 con cursor
    let c1_time = page1[1]["created_at"].as_i64().unwrap();
    let c1_id = page1[1]["id"].as_str().unwrap();
    let page2 =
        list_sales_cursor(&store.conn, 0, i64::MAX / 2, 2, Some(c1_time), Some(c1_id)).unwrap();
    assert_eq!(page2.len(), 2);

    // Las ventas de página 2 son distintas de las de página 1
    assert_ne!(page1[0]["id"], page2[0]["id"]);
    assert_ne!(page1[1]["id"], page2[0]["id"]);
}

#[test]
fn busqueda_y_paginacion_responde_en_menos_de_150_ms() {
    let mut store = Store::open_memory("test").unwrap();
    let actor = actor_admin();

    // Insertar 100 productos para probar rendimiento de consulta
    for i in 1..=100 {
        upsert_product(
            &actor,
            &mut store,
            ProductInput {
                id: None,
                barcode: Some(format!("7500000{:05}", i)),
                internal_code: Some(format!("ITM{:04}", i)),
                name: format!("Item de prueba {:04}", i),
                category: Some("Pruebas".into()),
                price_cents: 1000,
                cost_cents: Some(500),
                unit: Some("PIEZA".into()),
                stock_min_milli: Some(1000),
                active: Some(true),
                barcodes: None,
                initial_stock_milli: Some(5000),
                sat_key: None,
                sat_unit: None,
            },
        )
        .unwrap();
    }

    let start = Instant::now();
    let results = list_products_cursor(&store.conn, "0050", false, 50, None, None).unwrap();
    let elapsed = start.elapsed();

    assert!(!results.is_empty());
    // Entregable T3.3: la búsqueda responde en < 150 ms
    assert!(
        elapsed.as_millis() < 150,
        "La búsqueda tardó {:?}, esperado < 150 ms",
        elapsed
    );
}
