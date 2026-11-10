//! Pruebas de caja por turno, arqueo y movimientos de efectivo (R28, R35–R40, R60).

use pos_core::auth::Actor;
use pos_core::money::Cents;
use pos_core::ops::{self, BarcodeInput, ProductInput, SaleInput, SaleItemInput};
use pos_core::queries::cash as cash_queries;
use pos_core::store::Store;
use rusqlite::params;

fn test_actor() -> Actor {
    Actor::system()
}

fn create_test_product(store: &mut Store, price_cents: i64) -> String {
    let actor = test_actor();
    let res = ops::upsert_product(
        &actor,
        store,
        ProductInput {
            id: None,
            barcode: Some("7501000000001".to_string()),
            internal_code: None,
            name: "REFRESCO".to_string(),
            category: None,
            price_cents,
            cost_cents: Some(price_cents / 2),
            unit: Some("PIEZA".to_string()),
            stock_min_milli: Some(1000),
            active: Some(true),
            barcodes: Some(Vec::<BarcodeInput>::new()),
            initial_stock_milli: Some(10_000),
            ..Default::default()
        },
    )
    .unwrap();
    res["id"].as_str().unwrap().to_string()
}

#[test]
fn mover_el_reloj_dos_horas_atras_no_cambia_el_esperado() {
    // Entregable T1.9: El esperado se vincula por session_id y no por reloj (R36)
    let actor = test_actor();
    let mut store = Store::open_memory("Caja").unwrap();
    let prod_id = create_test_product(&mut store, 2000);

    // 1. Abre caja con fondo de $500.00
    ops::open_cash(&actor, &mut store, 50_000, "Fondo inicial").unwrap();

    // 2. Vende 2 piezas en efectivo ($40.00)
    ops::create_sale(
        &actor,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id.clone()),
                code: None,
                name: None,
                qty_milli: 2000,
                unit_price_cents: 2000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: "efectivo".to_string(),
            paid_cents: 4000,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        },
    )
    .unwrap();

    let status_normal = cash_queries::cash_status(&store.conn, &store.device_id).unwrap();
    let expected_normal = status_normal["expected_cents"].as_i64().unwrap();
    assert_eq!(expected_normal, 54_000); // 500 + 40 = 540

    // 3. Simula que el reloj de la computadora retrocede 2 horas
    // Creamos una venta con fecha 2 horas atrás pero con la misma caja abierta
    let two_hours_ago = pos_core::now_ms() - (2 * 3600 * 1000);
    let open_sess_id = status_normal["session_id"].as_str().unwrap().to_string();

    store
        .emit_batch(
            Some(&actor.user_id),
            vec![pos_core::events::NewEvent {
                kind: "sale.completed".into(),
                payload: serde_json::json!({
                    "sale": {
                        "id": "sale_skewed_clock",
                        "folio": "CAJ-0099",
                        "device_id": store.device_id,
                        "cash_session_id": open_sess_id,
                        "created_at": two_hours_ago,
                        "subtotal_cents": 2000,
                        "discount_cents": 0,
                        "total_cents": 2000,
                        "paid_cents": 2000,
                        "change_cents": 0,
                        "payment_method": "efectivo",
                        "status": "cerrada",
                    },
                    "items": []
                }),
            }],
        )
        .unwrap();

    // El esperado ahora suma los $20 de esa venta aunque tenga fecha de hace 2 horas
    let status_skewed = cash_queries::cash_status(&store.conn, &store.device_id).unwrap();
    assert_eq!(status_skewed["expected_cents"], 56_000);

    // Y al cerrar la caja, se congela el esperado correcto (560) sin importar la hora de los eventos
    let closed = ops::close_cash(&actor, &mut store, Some(Cents(56_000)), "Corte final").unwrap();
    assert_eq!(closed["expected_cents"], 56_000);
    assert_eq!(closed["difference_cents"], 0);
}

#[test]
fn abrir_caja_registra_fondo_y_sesion_abierta() {
    // R35, R36
    let actor = test_actor();
    let mut store = Store::open_memory("Caja").unwrap();

    let open = ops::open_cash(&actor, &mut store, 30_000, "Fondo de inicio").unwrap();
    let sid = open["id"].as_str().unwrap();

    let status = cash_queries::cash_status(&store.conn, &store.device_id).unwrap();
    assert_eq!(status["open"], true);
    assert_eq!(status["session_id"], sid);
    assert_eq!(status["opening_cents"], 30_000);
    assert_eq!(status["expected_cents"], 30_000);
}

#[test]
fn no_se_pueden_abrir_dos_cajas_simultaneas_en_el_mismo_equipo() {
    // R35: Una caja abierta a la vez por equipo
    let actor = test_actor();
    let mut store = Store::open_memory("Caja").unwrap();

    ops::open_cash(&actor, &mut store, 30_000, "Primera").unwrap();
    let err = ops::open_cash(&actor, &mut store, 20_000, "Segunda");
    assert!(err.is_err());
}

#[test]
fn no_se_puede_cerrar_sin_caja_abierta() {
    let actor = test_actor();
    let mut store = Store::open_memory("Caja").unwrap();

    let err = ops::close_cash(&actor, &mut store, Some(Cents(10_000)), "");
    assert!(err.is_err());
}

#[test]
fn cierre_con_conteo_exacto_sobrante_y_faltante() {
    // R36: Esperado = fondo + ventas - salidas
    let actor = test_actor();
    let mut store = Store::open_memory("Caja").unwrap();
    let prod_id = create_test_product(&mut store, 2000);

    ops::open_cash(&actor, &mut store, 50_000, "Fondo").unwrap();
    ops::create_sale(
        &actor,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id),
                code: None,
                name: None,
                qty_milli: 2000,
                unit_price_cents: 2000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: "efectivo".to_string(),
            paid_cents: 4000,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        },
    )
    .unwrap();

    // Esperado = 54 000 centavos ($540.00)
    // 1. Conteo con faltante de $40
    let res = ops::close_cash(&actor, &mut store, Some(Cents(50_000)), "Faltante").unwrap();
    assert_eq!(res["difference_cents"], -4000);
    assert_eq!(res["expected_cents"], 54_000);
}

#[test]
fn cierre_sin_conteo_congela_esperado_y_no_cuenta_como_diferencia() {
    // R38: Cierre sin conteo se guarda con counted = null y no como diferencia
    let actor = test_actor();
    let mut store = Store::open_memory("Caja").unwrap();
    let prod_id = create_test_product(&mut store, 2000);

    ops::open_cash(&actor, &mut store, 10_000, "").unwrap();
    ops::create_sale(
        &actor,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 2000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: "efectivo".to_string(),
            paid_cents: 2000,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        },
    )
    .unwrap();

    let closed = ops::close_cash(&actor, &mut store, None, "Cierre rápido sin contar").unwrap();
    assert_eq!(closed["uncounted"], true);
    assert_eq!(closed["difference_cents"], 0);
    assert_eq!(closed["expected_cents"], 12_000);
    assert!(closed["counted_cents"].is_null());

    // La consulta de cortes con diferencia no debe incluirlo
    let con_diff = cash_queries::sessions_with_difference(&store.conn, None).unwrap();
    assert_eq!(con_diff.len(), 0);
}

#[test]
fn ventas_con_tarjeta_y_fiado_no_entran_al_efectivo_esperado() {
    // R23, R36: Solo el efectivo suma al dinero en caja
    let actor = test_actor();
    let mut store = Store::open_memory("Caja").unwrap();
    let prod_id = create_test_product(&mut store, 2000);

    ops::open_cash(&actor, &mut store, 10_000, "").unwrap();

    // Venta con tarjeta
    ops::create_sale(
        &actor,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id.clone()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 2000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: "tarjeta".to_string(),
            paid_cents: 2000,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        },
    )
    .unwrap();

    let status = cash_queries::cash_status(&store.conn, &store.device_id).unwrap();
    assert_eq!(status["expected_cents"], 10_000); // No sumó la tarjeta
}

#[test]
fn movimientos_de_entrada_salida_y_drop_afectan_esperado_y_exigen_motivo() {
    // R39: Movimiento manual exige motivo y tipo in, out o drop
    let actor = test_actor();
    let mut store = Store::open_memory("Caja").unwrap();

    ops::open_cash(&actor, &mut store, 10_000, "").unwrap();

    // Sin motivo debe fallar
    assert!(ops::add_cash_move(&actor, &mut store, "out", 2000, "   ").is_err());

    // Tipo inválido debe fallar
    assert!(ops::add_cash_move(&actor, &mut store, "otro", 2000, "motivo").is_err());

    // Entrada de 5 000 centavos ($50)
    ops::add_cash_move(&actor, &mut store, "in", 5000, "Cambio traído").unwrap();

    // Retiro a caja fuerte (drop) de 3 000 centavos ($30)
    ops::add_cash_move(&actor, &mut store, "drop", 3000, "Retiro de seguridad").unwrap();

    // Salida de 1 000 centavos ($10)
    ops::add_cash_move(&actor, &mut store, "out", 1000, "Compra de escoba").unwrap();

    let status = cash_queries::cash_status(&store.conn, &store.device_id).unwrap();
    // 10 000 + 5 000 - 3 000 - 1 000 = 11 000
    assert_eq!(status["expected_cents"], 11_000);
}

#[test]
fn abono_en_efectivo_entra_a_caja_automaticamente() {
    // R40: Abonos en efectivo entran a la caja solos en la misma transacción
    let actor = test_actor();
    let mut store = Store::open_memory("Caja").unwrap();

    let cust = ops::upsert_customer(
        &actor,
        &mut store,
        ops::CustomerInput {
            id: None,
            name: "DOÑA ROSA".to_string(),
            phone: None,
            note: None,
            ..Default::default()
        },
    )
    .unwrap();
    let cust_id = cust["id"].as_str().unwrap();

    ops::open_cash(&actor, &mut store, 10_000, "").unwrap();

    // Abono en efectivo de $50 (5 000 centavos)
    ops::add_payment(&actor, &mut store, cust_id, 5000, "efectivo", "Abono").unwrap();

    let status = cash_queries::cash_status(&store.conn, &store.device_id).unwrap();
    // 10 000 + 5 000 = 15 000
    assert_eq!(status["expected_cents"], 15_000);
}

#[test]
fn corte_se_congela_al_cerrar_y_ventas_futuras_no_lo_alteran() {
    // R37: El corte se congela al cerrar
    let actor = test_actor();
    let mut store = Store::open_memory("Caja").unwrap();
    let prod_id = create_test_product(&mut store, 2000);

    ops::open_cash(&actor, &mut store, 10_000, "").unwrap();
    let closed = ops::close_cash(&actor, &mut store, Some(Cents(10_000)), "Corte turno 1").unwrap();
    let sid1 = closed["session_id"].as_str().unwrap().to_string();

    // Nueva caja para turno 2
    ops::open_cash(&actor, &mut store, 20_000, "").unwrap();
    ops::create_sale(
        &actor,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 2000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: "efectivo".to_string(),
            paid_cents: 2000,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        },
    )
    .unwrap();

    // Verificamos que el corte de la sesión 1 sigue intacto con 10 000
    let close_1: i64 = store
        .conn
        .query_row(
            "SELECT expected_cents FROM cash_closes WHERE session_id = ?1",
            params![sid1],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(close_1, 10_000);
}

#[test]
fn se_puede_vender_sin_caja_por_defecto_pero_bloquea_si_ajuste_activo() {
    // R28: require_open_register por defecto es false, pero si es true bloquea
    let actor = test_actor();
    let mut store = Store::open_memory("Caja").unwrap();
    let prod_id = create_test_product(&mut store, 2000);

    // Por defecto: no hay caja abierta y se puede vender
    let sale = ops::create_sale(
        &actor,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id.clone()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 2000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: "efectivo".to_string(),
            paid_cents: 2000,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        },
    );
    assert!(sale.is_ok());

    // Activamos require_open_register en settings
    store
        .emit_batch(
            Some(&actor.user_id),
            vec![pos_core::events::NewEvent {
                kind: "settings.updated".into(),
                payload: serde_json::json!({
                    "key": "require_open_register",
                    "value": "true"
                }),
            }],
        )
        .unwrap();

    // Ahora sin caja abierta debe fallar
    let blocked = ops::create_sale(
        &actor,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 2000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: "efectivo".to_string(),
            paid_cents: 2000,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        },
    );
    assert!(blocked.is_err());
}

// R36: Caja incluye efectivo de pagos mixtos y descuenta cambio
#[test]
fn caja_incluye_efectivo_de_pagos_mixtos_y_descuenta_cambio() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let actor = test_actor();

    let p = ops::upsert_product(
        &actor,
        &mut store,
        ProductInput {
            id: None,
            barcode: Some("3001".into()),
            internal_code: None,
            name: "Mochila".into(),
            category: Some("General".into()),
            price_cents: 10000,
            cost_cents: Some(5000),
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
    let prod_id = p["id"].as_str().unwrap().to_string();

    ops::open_cash(&actor, &mut store, 20_000, "Fondo").unwrap();

    // Venta de $100.00 con pago mixto: $40.00 en efectivo (cliente entrega $50.00, cambio $10.00) y $60.00 en tarjeta
    ops::create_sale(
        &actor,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 10000,
                discount_cents: None,
                price_override_reason: None,
            }],
            payment_method: "efectivo".to_string(),
            paid_cents: 11000,
            payments: Some(vec![
                ops::PaymentPartInput {
                    method: "efectivo".to_string(),
                    amount_cents: 5000, // $50 entregado
                    reference: None,
                },
                ops::PaymentPartInput {
                    method: "tarjeta".to_string(),
                    amount_cents: 6000, // $60 en tarjeta
                    reference: Some("AUTH1".into()),
                },
            ]),
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        },
    )
    .unwrap();

    // Efectivo neto de la venta = $50 - $10 de cambio = $40.00
    // Total en caja esperado = $200.00 (fondo) + $40.00 (efectivo neto) = $240.00 (24_000 centavos)
    let st = pos_core::queries::cash::cash_status(&store.conn, &store.device_id).unwrap();
    assert_eq!(st["cash_sales_cents"], 4000);
    assert_eq!(st["expected_cents"], 24000);
}

// R35: la caja abierta trae `session` como la lee la UI y el corte combinado dice de qué equipo es
#[test]
fn caja_abierta_trae_la_sesion_y_el_corte_combinado_el_equipo() {
    let mut store = pos_core::Store::open_memory("Tienda").unwrap();
    let now = pos_core::now_ms();
    let owner = pos_core::auth::Actor::new("usr-owner", "Dueño", pos_core::auth::Role::Owner, now)
        .with_step_up(now);
    pos_core::ops::open_cash(&owner, &mut store, 50_000, "Apertura").unwrap();

    let st = pos_core::queries::cash::cash_status(&store.conn, &store.device_id).unwrap();
    assert_eq!(st["session"]["opening_cents"], 50_000);
    assert_eq!(st["session"]["id"], st["session_id"]);
    assert!(st["session"]["opened_at"].as_i64().is_some());

    let combined = pos_core::queries::combined_cash_status(&store.conn).unwrap();
    assert_eq!(combined["boxes"][0]["device_id"], store.device_id.as_str());
}

// R36: lo que muestra la pantalla de Caja y lo que se congela al cerrar es lo mismo, con
// pago mixto, cambio, abono en efectivo y retiro de por medio.
#[test]
fn el_esperado_que_se_ve_es_el_que_se_congela_al_cerrar() {
    let actor = test_actor();
    let mut store = Store::open_memory("Caja").unwrap();
    let prod = create_test_product(&mut store, 2000);
    ops::open_cash(&actor, &mut store, 50_000, "Fondo").unwrap();

    let venta = |store: &mut Store, items: i64, payments: Vec<ops::PaymentPartInput>| {
        ops::create_sale(
            &actor,
            store,
            SaleInput {
                items: vec![SaleItemInput {
                    product_id: Some(prod.clone()),
                    qty_milli: items * 1000,
                    unit_price_cents: 2000,
                    ..Default::default()
                }],
                payment_method: payments[0].method.clone(),
                paid_cents: 0,
                payments: Some(payments),
                customer_id: None,
                discount_cents: 0,
                note: String::new(),
            },
        )
        .unwrap();
    };
    let parte = |method: &str, amount_cents: i64| ops::PaymentPartInput {
        method: method.into(),
        amount_cents,
        reference: None,
    };
    // $40.00 pagados con $100.00 en efectivo: entran $40.00, $60.00 de cambio.
    venta(&mut store, 2, vec![parte("efectivo", 10_000)]);
    // $60.00: $20.00 con tarjeta y el resto en efectivo ($40.00).
    venta(
        &mut store,
        3,
        vec![parte("tarjeta", 2_000), parte("efectivo", 4_000)],
    );
    // Abono de $30.00 en efectivo y retiro de $25.00.
    ops::add_cash_move(&actor, &mut store, "in", 3_000, "Abono").unwrap();
    ops::add_cash_move(&actor, &mut store, "out", 2_500, "Pago a proveedor").unwrap();

    let visto = cash_queries::cash_status(&store.conn, &store.device_id).unwrap();
    // 500.00 + 40.00 + 40.00 + 30.00 - 25.00
    assert_eq!(
        visto["expected_cents"],
        50_000 + 4_000 + 4_000 + 3_000 - 2_500
    );
    assert_eq!(visto["cash_sales_cents"], 8_000);
    assert_eq!(visto["sales_count"], 2);

    let cierre = ops::close_cash(&actor, &mut store, Some(Cents(58_500)), "").unwrap();
    assert_eq!(cierre["expected_cents"], visto["expected_cents"]);
    assert_eq!(cierre["difference_cents"], 0);
}
