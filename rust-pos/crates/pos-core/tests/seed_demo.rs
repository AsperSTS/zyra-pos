//! Datos de demostración: se cargan una sola vez y solo en una tienda vacía.

use pos_core::queries::{list_customers, list_products};
use pos_core::seed::seed_demo;
use pos_core::Store;

#[test]
fn la_demostracion_carga_productos_con_stock_y_clientes_una_sola_vez() {
    let mut store = Store::open_memory("Demo").unwrap();

    let cargados = seed_demo(&mut store).unwrap();
    assert!(cargados > 0);
    let productos = list_products(&store.conn, "", false, 1000).unwrap();
    assert_eq!(productos.len(), cargados);
    assert!(
        productos
            .iter()
            .all(|p| p["stock_milli"].as_i64().unwrap_or(0) > 0),
        "cada producto trae stock inicial"
    );
    assert_eq!(list_customers(&store.conn, "").unwrap().len(), 3);

    // Segunda vez: la tienda ya tiene productos, no se duplica nada.
    assert_eq!(seed_demo(&mut store).unwrap(), 0);
    assert_eq!(
        list_products(&store.conn, "", false, 1000).unwrap().len(),
        cargados
    );
    assert_eq!(list_customers(&store.conn, "").unwrap().len(), 3);
}

#[test]
fn la_demostracion_no_se_carga_sobre_una_tienda_con_productos() {
    use pos_core::ops::{upsert_product, ProductInput};
    use pos_core::Actor;
    let mut store = Store::open_memory("Real").unwrap();
    upsert_product(
        &Actor::system(),
        &mut store,
        ProductInput {
            id: None,
            barcode: Some("111".into()),
            internal_code: None,
            name: "Mío".into(),
            category: None,
            price_cents: 100,
            cost_cents: None,
            unit: None,
            stock_min_milli: None,
            active: None,
            barcodes: None,
            initial_stock_milli: None,
            sat_key: None,
            sat_unit: None,
        },
    )
    .unwrap();
    assert_eq!(seed_demo(&mut store).unwrap(), 0);
    assert_eq!(
        list_products(&store.conn, "", false, 1000).unwrap().len(),
        1
    );
    assert!(list_customers(&store.conn, "").unwrap().is_empty());
}
