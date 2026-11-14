//! Regresiones de la revisión FIX4 en ventas, caja y pedidos (R18, R23, R24, R25, R36, R37, R69, R71).

use pos_core::auth::{Actor, Role};
use pos_core::dto::promotions::SetCustomerPriceInput;
use pos_core::dto::{CreateOrderInput, DeliverOrderInput, OrderItemInput, OrderPaymentPartInput};
use pos_core::money::Cents;
use pos_core::ops::orders::{create_order, deliver_order};
use pos_core::ops::{
    self, CustomerInput, PaymentPartInput, ProductInput, SaleInput, SaleItemInput,
};
use pos_core::queries;
use pos_core::Store;
use serde_json::Value;

fn owner() -> Actor {
    let now = pos_core::now_ms();
    Actor::new("usr-owner", "Dueño", Role::Owner, now).with_step_up(now)
}

fn cashier() -> Actor {
    Actor::new("usr-cajero", "Cajero", Role::Cashier, pos_core::now_ms())
}

fn product(store: &mut Store, name: &str, price_cents: i64) -> String {
    let created = ops::upsert_product(
        &owner(),
        store,
        ProductInput {
            name: name.into(),
            price_cents,
            cost_cents: Some(price_cents / 2),
            unit: Some("PZA".into()),
            initial_stock_milli: Some(20_000),
            ..ProductInput::default()
        },
    )
    .unwrap();
    created["id"].as_str().unwrap().to_string()
}

fn customer(store: &mut Store) -> String {
    let created = ops::upsert_customer(
        &owner(),
        store,
        CustomerInput {
            id: None,
            name: "María López".into(),
            phone: None,
            note: None,
            tax_id: None,
            tax_name: None,
            tax_zip: None,
            tax_regime: None,
        },
    )
    .unwrap();
    created["id"].as_str().unwrap().to_string()
}

fn one_item(product_id: &str, unit_price_cents: i64) -> Vec<SaleItemInput> {
    vec![SaleItemInput {
        product_id: Some(product_id.to_string()),
        qty_milli: 1000,
        unit_price_cents,
        ..SaleItemInput::default()
    }]
}

fn cash_sale(store: &mut Store, product_id: &str, price: i64) -> Value {
    ops::create_sale(
        &cashier(),
        store,
        SaleInput {
            items: one_item(product_id, price),
            payment_method: "efectivo".into(),
            paid_cents: price,
            ..SaleInput::default()
        },
    )
    .unwrap()
}

fn part(method: &str, amount_cents: i64) -> PaymentPartInput {
    PaymentPartInput {
        method: method.into(),
        amount_cents,
        reference: None,
    }
}

fn expected_cash(store: &Store) -> i64 {
    let status = queries::cash_status(&store.conn, &store.device_id).unwrap();
    status["expected_cents"].as_i64().unwrap()
}

// R71, R25: el precio especial del cliente es una promoción de la línea, no un cambio de precio.
#[test]
fn un_cajero_cobra_el_precio_especial_del_cliente_sin_permiso_de_cambiar_precio() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let pid = product(&mut store, "ACEITE MOTOR", 2500);
    let cid = customer(&mut store);
    ops::set_customer_price(
        &owner(),
        &mut store,
        SetCustomerPriceInput {
            customer_id: cid.clone(),
            product_id: pid.clone(),
            special_price_cents: 1500,
        },
    )
    .unwrap();

    // La caja manda el precio de lista de la cotización; el núcleo aplica el precio del cliente.
    let sale = ops::create_sale(
        &cashier(),
        &mut store,
        SaleInput {
            items: one_item(&pid, 2500),
            payment_method: "efectivo".into(),
            paid_cents: 1500,
            customer_id: Some(cid.clone()),
            ..SaleInput::default()
        },
    )
    .unwrap();

    assert_eq!(sale["total_cents"], 1500);
    let detail = queries::get_sale(&store.conn, sale["id"].as_str().unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(detail["items"][0]["unit_price_cents"], 2500);
    assert_eq!(detail["items"][0]["discount_cents"], 1000);
    assert_eq!(
        detail["items"][0]["promo_id"],
        format!("cust_special:{cid}")
    );
}

// R25: sin cliente, cobrar a otro precio sigue pidiendo permiso y motivo.
#[test]
fn un_cajero_no_cobra_a_otro_precio_aunque_exista_un_precio_de_cliente() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let pid = product(&mut store, "ACEITE MOTOR", 2500);
    let err = ops::create_sale(
        &cashier(),
        &mut store,
        SaleInput {
            items: one_item(&pid, 1500),
            payment_method: "efectivo".into(),
            paid_cents: 1500,
            ..SaleInput::default()
        },
    );
    assert!(err.is_err());
}

// R18: el anticipo solo paga al liquidar un apartado o encargo.
#[test]
fn el_anticipo_no_paga_una_venta_de_mostrador() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let pid = product(&mut store, "MOCHILA", 10_000);
    let err = ops::create_sale(
        &cashier(),
        &mut store,
        SaleInput {
            items: one_item(&pid, 10_000),
            payment_method: "anticipo".into(),
            payments: Some(vec![part("anticipo", 10_000)]),
            ..SaleInput::default()
        },
    )
    .unwrap_err();
    assert!(err.to_string().contains("anticipo"), "{err}");
    let sales: i64 = store
        .conn
        .query_row("SELECT COUNT(*) FROM sales", [], |r| r.get(0))
        .unwrap();
    assert_eq!(sales, 0);
}

// R24: el crédito del fiado queda ligado a la venta y muestra su folio real, no uno vacío.
#[test]
fn el_credito_de_una_venta_a_fiado_muestra_el_folio_de_la_venta() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let pid = product(&mut store, "MOCHILA", 10_000);
    let cid = customer(&mut store);
    let sale = ops::create_sale(
        &cashier(),
        &mut store,
        SaleInput {
            items: one_item(&pid, 10_000),
            payment_method: "fiado".into(),
            payments: Some(vec![part("fiado", 10_000)]),
            customer_id: Some(cid.clone()),
            ..SaleInput::default()
        },
    )
    .unwrap();
    let folio = sale["folio"].as_str().unwrap();
    assert!(!folio.is_empty());

    let credits = queries::list_credits(&store.conn, Some(&cid), store.clock.now_ms()).unwrap();
    assert_eq!(credits.len(), 1);
    assert_eq!(credits[0]["folio"], folio);
    let notes = credits[0]["notes"].as_str().unwrap();
    assert!(!notes.trim_end().ends_with("folio"), "nota: {notes:?}");
}

// R23: una venta con dos formas de pago queda como mixta y el reporte reparte lo de cada forma.
#[test]
fn una_venta_mixta_se_reporta_por_cada_forma_de_pago_sin_el_cambio() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let pid = product(&mut store, "MOCHILA", 10_000);
    // $100: tarjeta $60 y efectivo $50 recibido (cambio $10).
    let sale = ops::create_sale(
        &cashier(),
        &mut store,
        SaleInput {
            items: one_item(&pid, 10_000),
            payment_method: "efectivo".into(),
            payments: Some(vec![part("efectivo", 5000), part("tarjeta", 6000)]),
            ..SaleInput::default()
        },
    )
    .unwrap();
    assert_eq!(sale["change_cents"], 1000);

    let detail = queries::get_sale(&store.conn, sale["id"].as_str().unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(detail["payment_method"], "mixto");

    let now = store.clock.now_ms();
    let report = queries::report(&store.conn, now - 60_000, now + 60_000).unwrap();
    let by_method = report["by_method"].as_array().unwrap();
    let total_of = |method: &str| {
        by_method
            .iter()
            .find(|m| m["method"] == method)
            .map(|m| m["total_cents"].as_i64().unwrap())
    };
    assert_eq!(total_of("tarjeta"), Some(6000));
    assert_eq!(total_of("efectivo"), Some(4000));
    assert_eq!(total_of("mixto"), None);
    let sum: i64 = by_method
        .iter()
        .map(|m| m["total_cents"].as_i64().unwrap())
        .sum();
    assert_eq!(sum, 10_000);
}

// R36, R37: el corte cerrado no cambia, y el efectivo que se regresa hoy sale de la caja de hoy.
#[test]
fn cancelar_una_venta_de_un_turno_cerrado_saca_el_efectivo_de_la_caja_abierta() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let pid = product(&mut store, "MOCHILA", 10_000);
    ops::open_cash(&owner(), &mut store, 50_000, "Ayer").unwrap();
    let sale = cash_sale(&mut store, &pid, 10_000);
    let closed = ops::close_cash(&owner(), &mut store, Some(Cents(60_000)), "").unwrap();
    assert_eq!(closed["expected_cents"], 60_000);

    ops::open_cash(&owner(), &mut store, 20_000, "Hoy").unwrap();
    let cancelled = ops::cancel_sale(
        &owner(),
        &mut store,
        sale["id"].as_str().unwrap(),
        "Cliente regresó la mochila",
    )
    .unwrap();

    assert_eq!(cancelled["cash_out_cents"], 10_000);
    assert_eq!(expected_cash(&store), 10_000);
    // R37: el corte de ayer sigue como se congeló.
    let closes = queries::list_cash_closes(&store.conn, 10).unwrap();
    let yesterday = closes
        .iter()
        .find(|c| c["opening_cents"] == 50_000)
        .unwrap();
    assert_eq!(yesterday["expected_cents"], 60_000);
}

// R36: en el mismo turno la venta cancelada deja de contar; no se resta dos veces.
#[test]
fn cancelar_una_venta_del_turno_abierto_no_registra_una_salida_extra() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let pid = product(&mut store, "MOCHILA", 10_000);
    ops::open_cash(&owner(), &mut store, 20_000, "Hoy").unwrap();
    let sale = cash_sale(&mut store, &pid, 10_000);
    assert_eq!(expected_cash(&store), 30_000);

    let cancelled =
        ops::cancel_sale(&owner(), &mut store, sale["id"].as_str().unwrap(), "Error").unwrap();
    assert_eq!(cancelled["cash_out_cents"], 0);
    assert_eq!(expected_cash(&store), 20_000);
}

fn special_order(store: &mut Store, customer_id: &str, deposit_cents: i64) -> String {
    create_order(
        &cashier(),
        store,
        CreateOrderInput {
            kind: "special_order".into(),
            customer_id: customer_id.to_string(),
            items: vec![OrderItemInput {
                product_id: None,
                name: "Pastel personalizado".into(),
                qty_milli: 1000,
                unit_price_cents: 50_000,
            }],
            deposit_cents,
            deposit_method: (deposit_cents > 0).then(|| "efectivo".to_string()),
            due_date: None,
            note: None,
        },
    )
    .unwrap()
    .id
}

fn deliver(store: &mut Store, order_id: &str, parts: Vec<(&str, i64)>) -> pos_core::Result<Value> {
    let method = parts.first().map(|p| p.0).unwrap_or("efectivo").to_string();
    deliver_order(
        &cashier(),
        store,
        DeliverOrderInput {
            order_id: order_id.to_string(),
            payment_method: method,
            payments: Some(
                parts
                    .into_iter()
                    .map(|(method, amount_cents)| OrderPaymentPartInput {
                        method: method.into(),
                        amount_cents,
                        reference: None,
                    })
                    .collect(),
            ),
            paid_cents: None,
            note: None,
        },
    )
}

// R69, R23: liquidar con tarjeta no mete efectivo a la caja y la venta guarda la forma real.
#[test]
fn entregar_un_pedido_con_tarjeta_no_entra_a_caja_y_guarda_la_forma_de_pago() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let cid = customer(&mut store);
    ops::open_cash(&owner(), &mut store, 10_000, "Fondo").unwrap();
    let order_id = special_order(&mut store, &cid, 0);

    let res = deliver(&mut store, &order_id, vec![("tarjeta", 50_000)]).unwrap();
    assert_eq!(expected_cash(&store), 10_000);
    let sale = queries::get_sale(&store.conn, res["saleId"].as_str().unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(sale["payment_method"], "tarjeta");
    assert_eq!(sale["paid_cents"], 50_000);
    assert_eq!(sale["change_cents"], 0);
}

// R69, R23: el efectivo de más da cambio; a la caja entra solo el saldo.
#[test]
fn entregar_un_pedido_con_efectivo_de_mas_da_cambio_y_solo_el_saldo_entra_a_caja() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let cid = customer(&mut store);
    ops::open_cash(&owner(), &mut store, 10_000, "Fondo").unwrap();
    let order_id = special_order(&mut store, &cid, 20_000);
    assert_eq!(expected_cash(&store), 30_000);

    // Saldo $300; el cliente entrega $500.
    let res = deliver(&mut store, &order_id, vec![("efectivo", 50_000)]).unwrap();
    assert_eq!(res["changeCents"], 20_000);
    assert_eq!(expected_cash(&store), 60_000);
    let sale = queries::get_sale(&store.conn, res["saleId"].as_str().unwrap())
        .unwrap()
        .unwrap();
    // Anticipo + efectivo de hoy: pago mixto. Pagado − cambio = total.
    assert_eq!(sale["payment_method"], "mixto");
    assert_eq!(sale["change_cents"], 20_000);
    assert_eq!(
        sale["paid_cents"].as_i64().unwrap() - sale["change_cents"].as_i64().unwrap(),
        sale["total_cents"].as_i64().unwrap()
    );
}

// R69, R24: un pedido no se liquida a fiado (no abriría crédito) ni con montos inválidos.
#[test]
fn entregar_un_pedido_rechaza_fiado_montos_en_cero_y_pagos_que_no_alcanzan() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let cid = customer(&mut store);
    let order_id = special_order(&mut store, &cid, 0);

    assert!(deliver(&mut store, &order_id, vec![("fiado", 50_000)]).is_err());
    assert!(deliver(&mut store, &order_id, vec![("anticipo", 50_000)]).is_err());
    assert!(deliver(&mut store, &order_id, vec![("efectivo", 0)]).is_err());
    assert!(deliver(&mut store, &order_id, vec![("efectivo", 40_000)]).is_err());
    assert!(deliver(&mut store, &order_id, vec![("tarjeta", 60_000)]).is_err());
    assert!(deliver(
        &mut store,
        &order_id,
        vec![
            ("tarjeta", 30_000),
            ("efectivo", -30_000),
            ("efectivo", 50_000)
        ]
    )
    .is_err());

    let order = queries::get_order(&store.conn, &order_id).unwrap().unwrap();
    assert_eq!(order.status, "pending");
    let sales: i64 = store
        .conn
        .query_row("SELECT COUNT(*) FROM sales", [], |r| r.get(0))
        .unwrap();
    assert_eq!(sales, 0);
}

// R38: el cierre sin conteo cierra de verdad el turno y guarda el conteo vacío, no cero.
#[test]
fn cerrar_caja_sin_conteo_cierra_el_turno_y_permite_abrir_otro() {
    let mut store = Store::open_memory("Tienda").unwrap();
    ops::open_cash(&owner(), &mut store, 50_000, "Fondo").unwrap();
    ops::close_cash(&owner(), &mut store, None, "Sin contar").unwrap();

    let status = queries::cash_status(&store.conn, &store.device_id).unwrap();
    assert_eq!(status["open"], false);
    let closes = queries::list_cash_closes(&store.conn, 10).unwrap();
    assert_eq!(closes.len(), 1);
    assert!(closes[0]["declared_cents"].is_null());
    assert_eq!(closes[0]["expected_cents"], 50_000);
    // No cuenta como diferencia y el siguiente turno se puede abrir.
    assert!(queries::cash::sessions_with_difference(&store.conn, None)
        .unwrap()
        .is_empty());
    ops::open_cash(&owner(), &mut store, 10_000, "Otro turno").unwrap();
}
