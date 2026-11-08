//! Pruebas de integración para ajustes del negocio y primer arranque (T2.11, R28, R54).

use std::collections::HashMap;

use pos_core::auth::{Actor, Role};
use pos_core::now_ms;
use pos_core::ops::cash::open_cash;
use pos_core::ops::catalog::{upsert_product, ProductInput};
use pos_core::ops::sales::{create_sale, SaleInput, SaleItemInput, PAYMENT_CASH};
use pos_core::ops::settings::{
    setup_business, update_setting, update_settings, InitialSetupInput, KEY_BUSINESS_NAME,
    KEY_REQUIRE_OPEN_REGISTER,
};
use pos_core::queries::catalog::list_products;
use pos_core::queries::settings::{get_all_settings, get_setting};
use pos_core::queries::users::needs_initial_setup;
use pos_core::store::Store;

fn actor_cashier() -> Actor {
    let now = now_ms();
    Actor::new("u-cashier", "Cajero", Role::Cashier, now)
}

#[test]
fn prueba_primer_arranque_crea_dueno_y_ajustes() {
    // R54: Tienda real arranca vacía de datos demo
    let mut store = Store::open_memory("Caja 1").unwrap();

    assert!(needs_initial_setup(&store.conn).unwrap());

    let actor = setup_business(
        &mut store,
        InitialSetupInput {
            business_name: "Abarrotes La Esperanza".into(),
            owner_name: "Rosa".into(),
            owner_username: Some("ROSA".into()),
            pin: "5829".into(),
            require_open_register: Some(true),
            seed_demo_data: Some(false), // R54
        },
    )
    .expect("setup inicial exitoso");

    assert_eq!(actor.name, "ROSA");
    assert_eq!(actor.role, Role::Owner);
    assert!(!needs_initial_setup(&store.conn).unwrap());

    let s = get_all_settings(&store.conn).unwrap();
    assert_eq!(s["businessName"], "Abarrotes La Esperanza");
    assert_eq!(s["requireOpenRegister"], true); // R28
    assert_eq!(s["seedDemoData"], false); // R54

    // R54: La base arranca sin productos si no se pidieron demo
    let prods = list_products(&store.conn, "", false, 10).unwrap();
    assert_eq!(prods.len(), 0);
}

#[test]
fn prueba_no_se_puede_repetir_el_setup_inicial() {
    let mut store = Store::open_memory("Caja 1").unwrap();

    setup_business(
        &mut store,
        InitialSetupInput {
            business_name: "Abarrotes La Esperanza".into(),
            owner_name: "Rosa".into(),
            owner_username: None,
            pin: "5829".into(),
            require_open_register: None,
            seed_demo_data: None,
        },
    )
    .unwrap();

    // Intentar segundo setup debe fallar
    let err = setup_business(
        &mut store,
        InitialSetupInput {
            business_name: "Intruso".into(),
            owner_name: "Carlos".into(),
            owner_username: None,
            pin: "1357".into(),
            require_open_register: None,
            seed_demo_data: None,
        },
    );
    assert!(err.is_err());
}

#[test]
fn prueba_require_open_register_bloquea_ventas_si_no_hay_caja() {
    // R28: Si require_open_register está activo, no se vende sin caja abierta
    let mut store = Store::open_memory("Caja 1").unwrap();

    let owner = setup_business(
        &mut store,
        InitialSetupInput {
            business_name: "Tienda".into(),
            owner_name: "Rosa".into(),
            owner_username: None,
            pin: "5829".into(),
            require_open_register: Some(true), // R28 activo
            seed_demo_data: None,
        },
    )
    .unwrap();

    let p = upsert_product(
        &owner,
        &mut store,
        ProductInput {
            id: None,
            name: "DETERGENTE".into(),
            barcode: Some("750123".into()),
            category: None,
            price_cents: 2_500,
            cost_cents: Some(1_500),
            initial_stock_milli: Some(10_000),
            unit: Some("PIEZA".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap().to_string();

    // Venta sin abrir caja -> rechazada (R28)
    let err_sale = create_sale(
        &owner,
        &mut store,
        SaleInput {
            customer_id: None,
            items: vec![SaleItemInput {
                product_id: Some(prod_id.clone()),
                code: None,
                name: None,
                qty_milli: 1_000,
                unit_price_cents: 2_500,
                discount_cents: None,

                price_override_reason: None,
            }],
            discount_cents: 0,
            payments: None,
            paid_cents: 2_500,
            payment_method: PAYMENT_CASH.into(),
            note: String::new(),
        },
    );
    assert!(
        err_sale.is_err(),
        "debe exigir caja abierta cuando require_open_register = true (R28)"
    );

    // Abrir caja
    open_cash(&owner, &mut store, 50_000, "Apertura turno").unwrap();

    // Ahora la venta procede exitosamente
    let ok_sale = create_sale(
        &owner,
        &mut store,
        SaleInput {
            customer_id: None,
            items: vec![SaleItemInput {
                product_id: Some(prod_id),
                code: None,
                name: None,
                qty_milli: 1_000,
                unit_price_cents: 2_500,
                discount_cents: None,

                price_override_reason: None,
            }],
            discount_cents: 0,
            payments: None,
            paid_cents: 2_500,
            payment_method: PAYMENT_CASH.into(),
            note: String::new(),
        },
    );
    assert!(ok_sale.is_ok());
}

#[test]
fn prueba_actualizar_ajustes_exige_permiso_configuracion() {
    let mut store = Store::open_memory("Caja 1").unwrap();

    let owner = setup_business(
        &mut store,
        InitialSetupInput {
            business_name: "Tienda".into(),
            owner_name: "Rosa".into(),
            owner_username: None,
            pin: "5829".into(),
            require_open_register: None,
            seed_demo_data: None,
        },
    )
    .unwrap();

    let cashier = actor_cashier();

    // Cajero intenta cambiar configuración -> error de permiso
    let err = update_setting(&cashier, &mut store, KEY_BUSINESS_NAME, "Nuevo Nombre");
    assert!(err.is_err());

    // Dueño actualiza configuración
    update_setting(&owner, &mut store, KEY_BUSINESS_NAME, "Abarrotes Don Pepe").unwrap();
    assert_eq!(
        get_setting(&store.conn, KEY_BUSINESS_NAME)
            .unwrap()
            .unwrap(),
        "Abarrotes Don Pepe"
    );

    // Actualización por lote
    let mut updates = HashMap::new();
    updates.insert(KEY_REQUIRE_OPEN_REGISTER.into(), "false".into());
    updates.insert("receipt_footer".into(), "Vuelva pronto".into());
    update_settings(&owner, &mut store, updates).unwrap();

    let s = get_all_settings(&store.conn).unwrap();
    assert_eq!(s["requireOpenRegister"], false);
    assert_eq!(s["receiptFooter"], "Vuelva pronto");
}
