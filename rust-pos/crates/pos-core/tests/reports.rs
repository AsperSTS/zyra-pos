//! Pruebas de reportes básicos, comparativa, CSV y vista combinada (T2.8, R19, R35).

use pos_core::auth::{Actor, Role};
use pos_core::now_ms;
use pos_core::ops::cash::open_cash;
use pos_core::ops::catalog::{upsert_product, ProductInput};
use pos_core::ops::returns::{register_refund, RefundItemInput, RegisterRefundInput};
use pos_core::ops::sales::{
    create_sale, PaymentPartInput, SaleInput, SaleItemInput, PAYMENT_CARD, PAYMENT_CASH,
};
use pos_core::queries::cash::combined_cash_status;
use pos_core::queries::reports::{export_sales_csv, report};
use pos_core::store::Store;

fn actor_owner() -> Actor {
    let now = now_ms();
    Actor::new("u-owner", "Dueño", Role::Owner, now).with_step_up(now + 3_600_000)
}

fn create_product(actor: &Actor, store: &mut Store, name: &str, price: i64, cost: i64) -> String {
    let p = upsert_product(
        actor,
        store,
        ProductInput {
            id: None,
            name: name.to_string(),
            barcode: Some(format!("bar_{}", name)),
            category: Some("General".to_string()),
            price_cents: price,
            cost_cents: Some(cost),
            initial_stock_milli: Some(100_000),
            unit: Some("PIEZA".to_string()),
            ..Default::default()
        },
    )
    .unwrap();
    p["id"].as_str().unwrap().to_string()
}

#[test]
fn prueba_totales_utilidad_y_margen_con_costo_congelado() {
    // R19: La venta congela costo y precio unitario al momento
    let actor = actor_owner();
    let mut store = Store::open_memory("Caja").unwrap();
    open_cash(&actor, &mut store, 100_000, "Apertura").unwrap();

    let prod = create_product(&actor, &mut store, "REFRESCO", 10_000, 6_000); // Venta $100, Costo $60

    let start = now_ms();

    // Venta de 1 refresco: Total $100.00, Costo $60.00 -> Utilidad $40.00 (Margen 40%)
    create_sale(
        &actor,
        &mut store,
        SaleInput {
            customer_id: None,
            items: vec![SaleItemInput {
                product_id: Some(prod),
                code: None,
                name: None,
                qty_milli: 1_000,
                unit_price_cents: 10_000,
                discount_cents: None,

                price_override_reason: None,
            }],
            discount_cents: 0,
            payments: None,
            paid_cents: 10_000,
            payment_method: PAYMENT_CASH.to_string(),
            note: String::new(),
        },
    )
    .unwrap();

    let end = now_ms() + 1000;

    let rep = report(&store.conn, start, end).unwrap();
    assert_eq!(rep["tickets"], 1);
    assert_eq!(rep["total_cents"], 10_000);
    assert_eq!(rep["profit_cents"], 4_000); // 10_000 - 6_000
    let margin = rep["margin_pct"].as_f64().unwrap();
    assert!((margin - 40.0).abs() < 0.01);
}

#[test]
fn prueba_devoluciones_reducen_ventas_y_costos_en_reporte() {
    let actor = actor_owner();
    let mut store = Store::open_memory("Caja").unwrap();
    open_cash(&actor, &mut store, 100_000, "Apertura").unwrap();

    let prod = create_product(&actor, &mut store, "GALLETAS", 5_000, 3_000); // $50 venta, $30 costo

    let start = now_ms();

    // Venta de 2 paquetes de galletas ($100 total, $60 costo)
    let s = create_sale(
        &actor,
        &mut store,
        SaleInput {
            customer_id: None,
            items: vec![SaleItemInput {
                product_id: Some(prod),
                code: None,
                name: None,
                qty_milli: 2_000,
                unit_price_cents: 5_000,
                discount_cents: None,

                price_override_reason: None,
            }],
            discount_cents: 0,
            payments: None,
            paid_cents: 10_000,
            payment_method: PAYMENT_CASH.to_string(),
            note: String::new(),
        },
    )
    .unwrap();

    let sale_id = s["id"].as_str().unwrap().to_string();

    // Consultar line_id para devolución
    let info = pos_core::queries::returns::sale_for_return(&store.conn, &sale_id).unwrap();
    let line_id = info["lines"][0]["saleItemId"].as_str().unwrap();

    // Devolución de 1 paquete ($50 devuelto, $30 costo recuperado)
    register_refund(
        &actor,
        &mut store,
        RegisterRefundInput {
            sale_id,
            items: vec![RefundItemInput {
                sale_item_id: line_id.to_string(),
                qty_milli: 1_000,
                restock: true,
            }],
            reason: "Cliente cambió de opinión".into(),
            reason_code: Some("regret".into()),
            method: None,
        },
    )
    .unwrap();

    let end = now_ms() + 1000;

    let rep = report(&store.conn, start, end).unwrap();
    assert_eq!(rep["gross_revenue_cents"], 10_000);
    assert_eq!(rep["refunds_cents"], 5_000);
    assert_eq!(rep["total_cents"], 5_000); // Venta neta = 50.00
    assert_eq!(rep["profit_cents"], 2_000); // Utilidad neta = 50 - 30 = 20.00
}

#[test]
fn prueba_devolucion_parcial_se_descuenta_de_by_method_y_cuadra_con_total_cents() {
    let actor = actor_owner();
    let mut store = Store::open_memory("Caja").unwrap();
    open_cash(&actor, &mut store, 100_000, "Apertura").unwrap();

    let prod = create_product(&actor, &mut store, "CAFE", 4_000, 2_000);
    let start = now_ms();

    // Venta 1: 2 piezas en efectivo ($80) con pago de $100 y cambio $20.
    let s1 = create_sale(
        &actor,
        &mut store,
        SaleInput {
            customer_id: None,
            items: vec![SaleItemInput {
                product_id: Some(prod.clone()),
                code: None,
                name: None,
                qty_milli: 2_000,
                unit_price_cents: 4_000,
                discount_cents: None,
                price_override_reason: None,
            }],
            discount_cents: 0,
            payments: Some(vec![PaymentPartInput {
                method: PAYMENT_CASH.into(),
                amount_cents: 10_000,
                reference: None,
            }]),
            paid_cents: 10_000,
            payment_method: PAYMENT_CASH.to_string(),
            note: String::new(),
        },
    )
    .unwrap();

    // Venta 2: 1 pieza con tarjeta ($40).
    create_sale(
        &actor,
        &mut store,
        SaleInput {
            customer_id: None,
            items: vec![SaleItemInput {
                product_id: Some(prod),
                code: None,
                name: None,
                qty_milli: 1_000,
                unit_price_cents: 4_000,
                discount_cents: None,
                price_override_reason: None,
            }],
            discount_cents: 0,
            payments: Some(vec![PaymentPartInput {
                method: PAYMENT_CARD.into(),
                amount_cents: 4_000,
                reference: None,
            }]),
            paid_cents: 4_000,
            payment_method: PAYMENT_CARD.to_string(),
            note: String::new(),
        },
    )
    .unwrap();

    // Devolución parcial de 1 pieza ($40) de la venta en efectivo.
    let s1_id = s1["id"].as_str().unwrap().to_string();
    let info = pos_core::queries::returns::sale_for_return(&store.conn, &s1_id).unwrap();
    let line_id = info["lines"][0]["saleItemId"].as_str().unwrap().to_string();
    register_refund(
        &actor,
        &mut store,
        RegisterRefundInput {
            sale_id: s1_id,
            items: vec![RefundItemInput {
                sale_item_id: line_id,
                qty_milli: 1_000,
                restock: true,
            }],
            reason: "Devolución parcial".into(),
            reason_code: None,
            method: Some(PAYMENT_CASH.into()),
        },
    )
    .unwrap();

    let end = now_ms() + 1_000;
    let rep = report(&store.conn, start, end).unwrap();
    assert_eq!(rep["gross_revenue_cents"], 12_000);
    assert_eq!(rep["refunds_cents"], 4_000);
    assert_eq!(rep["total_cents"], 8_000);

    let by_method = rep["by_method"].as_array().unwrap();
    let total_of = |method: &str| {
        by_method
            .iter()
            .find(|m| m["method"] == method)
            .map(|m| m["total_cents"].as_i64().unwrap())
    };
    assert_eq!(total_of("efectivo"), Some(4_000));
    assert_eq!(total_of("tarjeta"), Some(4_000));
    let by_method_sum: i64 = by_method
        .iter()
        .map(|m| m["total_cents"].as_i64().unwrap())
        .sum();
    assert_eq!(by_method_sum, rep["total_cents"].as_i64().unwrap());

    let dash =
        pos_core::queries::dashboard(&store.conn, pos_core::queries::Period::Today, end, true)
            .unwrap();
    let dash_sum: i64 = dash.payments.iter().map(|p| p.total_cents).sum();
    assert_eq!(dash_sum, dash.revenue.value);
}

#[test]
fn prueba_exportacion_csv_con_formato_correcto() {
    let actor = actor_owner();
    let mut store = Store::open_memory("Caja").unwrap();
    open_cash(&actor, &mut store, 100_000, "Apertura").unwrap();

    let prod = create_product(&actor, &mut store, "SOPA", 10_000, 6_000);

    let start = now_ms();

    create_sale(
        &actor,
        &mut store,
        SaleInput {
            customer_id: None,
            items: vec![SaleItemInput {
                product_id: Some(prod),
                code: None,
                name: None,
                qty_milli: 1_000,
                unit_price_cents: 10_000,
                discount_cents: None,

                price_override_reason: None,
            }],
            discount_cents: 0,
            payments: Some(vec![PaymentPartInput {
                method: PAYMENT_CARD.into(),
                amount_cents: 10_000,
                reference: None,
            }]),
            paid_cents: 10_000,
            payment_method: PAYMENT_CARD.to_string(),
            note: String::new(),
        },
    )
    .unwrap();

    let end = now_ms() + 1000;

    let (count, csv) = export_sales_csv(&store.conn, start, end).unwrap();
    assert_eq!(count, 1);
    assert!(csv.starts_with(
        "\u{feff}Folio,Fecha,Hora,Cliente,Forma de pago,Artículos,Total,Costo,Utilidad"
    ));
    assert!(csv.contains("Tarjeta"));
    assert!(csv.contains("100.00,60.00,40.00"));
}

#[test]
fn prueba_vista_combinada_todas_las_cajas() {
    // R35: Cada equipo cuadra su caja, el dueño ve vista combinada
    let actor = actor_owner();
    let mut store_pc = Store::open_memory("PC").unwrap();
    let mut store_tel = Store::open_memory("Telefono").unwrap();

    open_cash(&actor, &mut store_pc, 100_000, "Apertura PC").unwrap();
    open_cash(&actor, &mut store_tel, 50_000, "Apertura Teléfono").unwrap();

    // Sincronizar sesiones hacia store_pc
    let ev_tel = store_tel.export_since(None, 0, 100).unwrap();
    store_pc.import(&ev_tel).unwrap();

    let combined = combined_cash_status(&store_pc.conn).unwrap();
    assert_eq!(combined["open_boxes_count"], 2);
    assert_eq!(combined["total_opening_cents"], 150_000); // 100_000 + 50_000
    assert_eq!(combined["total_expected_cents"], 150_000);
}
