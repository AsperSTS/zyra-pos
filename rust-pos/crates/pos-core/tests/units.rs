use pos_core::auth::{Actor, Role};
use pos_core::ops::cart::{quote_cart, QuoteCartInput, QuoteItemInput};
use pos_core::ops::catalog::{upsert_product, ProductInput};
use pos_core::ops::sales::{create_sale, SaleInput, SaleItemInput, PAYMENT_CASH};
use pos_core::ops::units::{create_unit, CreateUnitInput};
use pos_core::queries::units::{get_unit, list_units};
use pos_core::store::Store;

fn make_test_store() -> (Store, Actor) {
    let store = Store::open_memory("test").expect("open memory store");
    let now = pos_core::now_ms();
    let actor = Actor::new("usr-owner", "Dueño", Role::Owner, now).with_step_up(now);
    (store, actor)
}

fn make_cashier_actor() -> Actor {
    let now = pos_core::now_ms();
    Actor::new("usr-cajero", "Cajero", Role::Cashier, now)
}

#[test]
fn test_unidades_base_sembradas_en_arranque() {
    // R58: Unidades base PZA, KG, G, L, ML, M, CM sembradas por defecto
    let (store, _) = make_test_store();
    let units = list_units(&store.conn).expect("listar unidades");

    let ids: Vec<&str> = units.iter().map(|u| u.id.as_str()).collect();
    assert!(ids.contains(&"PZA"));
    assert!(ids.contains(&"KG"));
    assert!(ids.contains(&"G"));
    assert!(ids.contains(&"L"));
    assert!(ids.contains(&"ML"));
    assert!(ids.contains(&"M"));
    assert!(ids.contains(&"CM"));

    let pza = get_unit(&store.conn, "PZA")
        .expect("get PZA")
        .expect("PZA existe");
    assert!(!pza.allow_fractional);

    let kg = get_unit(&store.conn, "KG")
        .expect("get KG")
        .expect("KG existe");
    assert!(kg.allow_fractional);
}

#[test]
fn test_creacion_unidad_personalizada() {
    // R58: Unidades propias del negocio como MEDIDA o CUARTILLO
    let (mut store, actor) = make_test_store();

    let created_id = create_unit(
        &actor,
        &mut store,
        CreateUnitInput {
            id: "CUARTILLO".into(),
            name: "Cuartillo".into(),
            symbol: Some("CTO".into()),
            allow_fractional: true,
        },
    )
    .expect("crear unidad");

    assert_eq!(created_id, "CUARTILLO");

    let u = get_unit(&store.conn, "CUARTILLO")
        .expect("query unit")
        .expect("unit found");
    assert_eq!(u.name, "Cuartillo");
    assert_eq!(u.symbol, "CTO");
    assert!(u.allow_fractional);
}

#[test]
fn test_validacion_permisos_crear_unidad() {
    // R48, R58: Requiere permiso EditarProducto (cajero no lo tiene)
    let (mut store, _) = make_test_store();
    let cashier = make_cashier_actor();

    let err = create_unit(
        &cashier,
        &mut store,
        CreateUnitInput {
            id: "BARRA".into(),
            name: "Barra".into(),
            symbol: None,
            allow_fractional: false,
        },
    )
    .unwrap_err();

    assert!(err.to_string().contains("no tiene permiso"));
}

#[test]
fn test_cotizacion_rechaza_decimales_en_pza() {
    // R2, R58: PZA rechaza cantidades fraccionarias
    let (store, _) = make_test_store();

    let input = QuoteCartInput {
        items: vec![QuoteItemInput {
            product_id: None,
            code: Some("123".into()),
            name: Some("Libreta".into()),
            qty_milli: 1500, // 1.5 piezas
            price_override_cents: Some(2500),
            discount: None,
            unit: Some("PZA".into()),
        }],
        cart_discount: None,
        customer_id: None,
    };

    let err = quote_cart(&store.conn, &input, store.clock.now_ms()).unwrap_err();
    assert!(err.to_string().contains("no acepta decimales"));
}

#[test]
fn test_cotizacion_acepta_decimales_en_kg_y_unidad_personalizada() {
    // R2, R58: Unidades continuas aceptan milésimas enteras
    let (mut store, actor) = make_test_store();

    create_unit(
        &actor,
        &mut store,
        CreateUnitInput {
            id: "MEDIDA".into(),
            name: "Medida".into(),
            symbol: None,
            allow_fractional: true,
        },
    )
    .expect("crear unidad medida");

    let input = QuoteCartInput {
        items: vec![
            QuoteItemInput {
                product_id: None,
                code: Some("MANZANA".into()),
                name: Some("Manzana".into()),
                qty_milli: 1750,                  // 1.750 kg
                price_override_cents: Some(4000), // $40.00 / kg
                discount: None,
                unit: Some("KG".into()),
            },
            QuoteItemInput {
                product_id: None,
                code: Some("FRIJOL".into()),
                name: Some("Frijol".into()),
                qty_milli: 2500, // 2.5 medidas
                price_override_cents: Some(1500),
                discount: None,
                unit: Some("MEDIDA".into()),
            },
        ],
        cart_discount: None,
        customer_id: None,
    };

    let res =
        quote_cart(&store.conn, &input, store.clock.now_ms()).expect("cotizar items fraccionarios");
    let total = res.get("totalCents").and_then(|v| v.as_i64()).unwrap();
    // Manzana: 1750 * 4000 / 1000 = 7000
    // Frijol: 2500 * 1500 / 1000 = 3750
    // Total: 10750
    assert_eq!(total, 10750);
}

#[test]
fn test_venta_rechaza_decimales_segun_unidad_de_producto() {
    // R2, R58: La venta valida allow_fractional del producto
    let (mut store, actor) = make_test_store();

    let prod = upsert_product(
        &actor,
        &mut store,
        ProductInput {
            id: None,
            barcode: Some("75010001".into()),
            internal_code: None,
            name: "Cuaderno".into(),
            category: None,
            price_cents: 3500,
            cost_cents: Some(2000),
            unit: Some("PZA".into()),
            stock_min_milli: None,
            active: Some(true),
            barcodes: None,
            initial_stock_milli: Some(100_000),
            sat_key: None,
            sat_unit: None,
        },
    )
    .expect("crear producto");

    let prod_id = prod.get("id").and_then(|v| v.as_str()).unwrap().to_string();

    let err = create_sale(
        &actor,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id),
                code: Some("75010001".into()),
                name: Some("Cuaderno".into()),
                qty_milli: 1250, // 1.25 piezas -> prohibido
                unit_price_cents: 3500,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.into(),
            paid_cents: 5000,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: "".into(),
        },
    )
    .unwrap_err();

    assert!(err.to_string().contains("no acepta decimales"));
}

#[test]
fn test_unidad_personalizada_entera_rechaza_decimales() {
    // R2, R58: Unidad propia sin permitir fracciones (ej. PAR)
    let (mut store, actor) = make_test_store();

    create_unit(
        &actor,
        &mut store,
        CreateUnitInput {
            id: "PAR".into(),
            name: "Par".into(),
            symbol: Some("PAR".into()),
            allow_fractional: false,
        },
    )
    .expect("crear unidad par");

    let input = QuoteCartInput {
        items: vec![QuoteItemInput {
            product_id: None,
            code: Some("CALCETIN".into()),
            name: Some("Calcetín".into()),
            qty_milli: 1500,
            price_override_cents: Some(3000),
            discount: None,
            unit: Some("PAR".into()),
        }],
        cart_discount: None,
        customer_id: None,
    };

    let err = quote_cart(&store.conn, &input, store.clock.now_ms()).unwrap_err();
    assert!(err.to_string().contains("no acepta decimales"));
}
