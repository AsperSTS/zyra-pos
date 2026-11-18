//! Fronteras del cobro: un centavo de menos, el pago exacto y el fiado con cliente en blanco.
//! Las pruebas de `sales.rs` usan diferencias grandes ($100 contra $150) o un cliente ausente;
//! estas fijan el borde exacto de cada regla (R23, R24).

use pos_core::auth::{Actor, Role};
use pos_core::ops::{
    create_sale, open_cash, upsert_product, PaymentPartInput, ProductInput, SaleInput,
    SaleItemInput,
};
use pos_core::Store;

fn dueno() -> Actor {
    let now = pos_core::now_ms();
    Actor::new("usr-owner", "Dueño", Role::Owner, now).with_step_up(now)
}

/// Tienda con caja abierta y un producto de $150.00.
fn tienda() -> (Store, String) {
    let mut store = Store::open_memory("Tienda").unwrap();
    let id = upsert_product(
        &dueno(),
        &mut store,
        ProductInput {
            name: "Playera".into(),
            price_cents: 15_000,
            initial_stock_milli: Some(10_000),
            ..ProductInput::default()
        },
    )
    .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    open_cash(&dueno(), &mut store, 50_000, "Apertura").unwrap();
    (store, id)
}

fn pago(method: &str, amount_cents: i64) -> PaymentPartInput {
    PaymentPartInput {
        method: method.into(),
        amount_cents,
        reference: None,
    }
}

fn vender(
    store: &mut Store,
    product: &str,
    payments: Vec<PaymentPartInput>,
    customer_id: Option<&str>,
) -> pos_core::Result<serde_json::Value> {
    let paid = payments.iter().map(|p| p.amount_cents).sum();
    create_sale(
        &dueno(),
        store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(product.into()),
                qty_milli: 1_000,
                unit_price_cents: 15_000,
                ..SaleItemInput::default()
            }],
            payment_method: payments
                .first()
                .map_or_else(|| "efectivo".into(), |p| p.method.clone()),
            paid_cents: paid,
            payments: Some(payments),
            customer_id: customer_id.map(str::to_string),
            ..SaleInput::default()
        },
    )
}

// R23
#[test]
fn un_centavo_menos_del_total_en_efectivo_se_rechaza() {
    let (mut store, id) = tienda();
    let error = vender(&mut store, &id, vec![pago("efectivo", 14_999)], None)
        .unwrap_err()
        .to_string();
    assert!(error.contains("no alcanza"), "{error}");
}

// R23
#[test]
fn el_efectivo_exacto_se_acepta_y_no_deja_cambio() {
    let (mut store, id) = tienda();
    let venta = vender(&mut store, &id, vec![pago("efectivo", 15_000)], None).unwrap();
    assert_eq!(venta["total_cents"], 15_000);
    assert_eq!(venta["change_cents"], 0);
}

// R23
#[test]
fn tarjeta_mas_efectivo_un_centavo_corto_se_rechaza() {
    let (mut store, id) = tienda();
    let error = vender(
        &mut store,
        &id,
        vec![pago("tarjeta", 10_000), pago("efectivo", 4_999)],
        None,
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("no alcanza"), "{error}");
}

// R24
#[test]
fn fiado_con_el_cliente_en_blanco_se_rechaza() {
    let (mut store, id) = tienda();
    let error = vender(
        &mut store,
        &id,
        vec![pago("fiado", 5_000), pago("efectivo", 10_000)],
        Some("   "),
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("nombre del cliente"), "{error}");
}
