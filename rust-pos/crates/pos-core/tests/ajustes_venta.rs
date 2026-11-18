//! La pantalla de Vender cobra con los importes que cotizó el núcleo: descuento por renglón,
//! precio manual y descuento a la venta. Estas pruebas fijan que cotizar y cobrar dan el mismo
//! total (R21, R25), tal como lo arma la interfaz.

use pos_core::auth::{Actor, Role};
use pos_core::ops::cart::{quote_cart, QuoteCartInput, QuoteDiscountInput, QuoteItemInput};
use pos_core::ops::{
    create_sale, open_cash, upsert_product, PaymentPartInput, ProductInput, SaleInput,
    SaleItemInput,
};
use pos_core::Store;

fn owner() -> Actor {
    let now = pos_core::now_ms();
    Actor::new("usr-owner", "Dueño", Role::Owner, now).with_step_up(now)
}

fn tienda() -> (Store, String) {
    let mut store = Store::open_memory("Tienda").unwrap();
    let actor = owner();
    let id = upsert_product(
        &actor,
        &mut store,
        ProductInput {
            name: "Refresco".into(),
            price_cents: 2_000,
            cost_cents: Some(1_500),
            initial_stock_milli: Some(20_000),
            ..ProductInput::default()
        },
    )
    .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    open_cash(&actor, &mut store, 50_000, "Apertura").unwrap();
    (store, id)
}

fn cotizar(
    store: &Store,
    product: &str,
    discount: Option<f64>,
    price: Option<i64>,
    cart: Option<i64>,
) -> serde_json::Value {
    let input = QuoteCartInput {
        items: vec![QuoteItemInput {
            product_id: Some(product.into()),
            code: None,
            name: None,
            qty_milli: 2_000,
            price_override_cents: price,
            discount: discount.map(|p| QuoteDiscountInput {
                percent: Some(p),
                amount_cents: None,
            }),
            unit: None,
        }],
        cart_discount: cart.map(|c| QuoteDiscountInput {
            percent: None,
            amount_cents: Some(c),
        }),
        customer_id: None,
    };
    quote_cart(&store.conn, &input, store.clock.now_ms()).unwrap()
}

/// Cobra como la interfaz: precio y descuento del renglón y descuento a la venta salen de la cotización.
fn cobrar(
    store: &mut Store,
    product: &str,
    quote: &serde_json::Value,
    reason: Option<&str>,
) -> pos_core::Result<serde_json::Value> {
    let line = &quote["lines"][0];
    let total = quote["totalCents"].as_i64().unwrap();
    create_sale(
        &owner(),
        store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(product.into()),
                qty_milli: 2_000,
                unit_price_cents: line["unitPriceCents"].as_i64().unwrap(),
                discount_cents: line["discountCents"].as_i64().filter(|d| *d > 0),
                price_override_reason: reason.map(str::to_string),
                ..SaleItemInput::default()
            }],
            payment_method: "efectivo".into(),
            paid_cents: total,
            payments: Some(vec![PaymentPartInput {
                method: "efectivo".into(),
                amount_cents: total,
                reference: None,
            }]),
            discount_cents: quote["cartDiscountCents"].as_i64().unwrap(),
            ..SaleInput::default()
        },
    )
}

#[test]
fn descuento_de_renglon_y_de_venta_cotizan_y_cobran_el_mismo_total() {
    let (mut store, id) = tienda();
    // 2 piezas a $20.00 = $40.00; 10 % de renglón = $4.00; descuento a la venta $3.00.
    let quote = cotizar(&store, &id, Some(10.0), None, Some(300));
    assert_eq!(quote["lineDiscountCents"], 400);
    assert_eq!(quote["cartDiscountCents"], 300);
    assert_eq!(quote["totalCents"], 3_300);
    let sale = cobrar(&mut store, &id, &quote, None).unwrap();
    assert_eq!(sale["total_cents"], 3_300);
}

#[test]
fn precio_manual_cotiza_y_cobra_con_su_motivo_y_sin_motivo_se_rechaza() {
    let (mut store, id) = tienda();
    let quote = cotizar(&store, &id, None, Some(1_500), None);
    assert_eq!(quote["totalCents"], 3_000);
    // R25: sin motivo no se cobra un precio distinto al de lista.
    let sin_motivo = cobrar(&mut store, &id, &quote, None)
        .unwrap_err()
        .to_string();
    assert!(sin_motivo.contains("motivo"), "{sin_motivo}");
    let sale = cobrar(&mut store, &id, &quote, Some("Producto dañado")).unwrap();
    assert_eq!(sale["total_cents"], 3_000);
}

#[test]
fn un_descuento_que_deja_el_renglon_en_cero_se_rechaza_al_cotizar() {
    let (store, id) = tienda();
    let input = QuoteCartInput {
        items: vec![QuoteItemInput {
            product_id: Some(id),
            code: None,
            name: None,
            qty_milli: 1_000,
            price_override_cents: None,
            discount: Some(QuoteDiscountInput {
                percent: None,
                amount_cents: Some(2_000),
            }),
            unit: None,
        }],
        cart_discount: None,
        customer_id: None,
    };
    let error = quote_cart(&store.conn, &input, store.clock.now_ms())
        .unwrap_err()
        .to_string();
    assert!(error.contains("cero o menos"), "{error}");
}

fn producto(store: &mut Store, name: &str, price_cents: i64) -> String {
    upsert_product(
        &owner(),
        store,
        ProductInput {
            name: name.into(),
            price_cents,
            initial_stock_milli: Some(10_000),
            ..ProductInput::default()
        },
    )
    .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string()
}

/// $1.00 y $100.00 con un descuento a la venta de $100.99: el total queda en $0.01 (pasa el tope
/// del total), pero al repartirlo el renglón de $1.00 queda en cero. Solo lo detiene la revisión
/// por renglón de R21, que va después del reparto.
fn dos_renglones(store: &mut Store) -> (String, String) {
    (
        producto(store, "Chicle", 100),
        producto(store, "Licuadora", 10_000),
    )
}

// R21
#[test]
fn el_reparto_del_descuento_a_la_venta_no_puede_dejar_un_renglon_en_cero_al_cotizar() {
    let (mut store, _) = tienda();
    let (chico, grande) = dos_renglones(&mut store);
    let renglon = |id: &str| QuoteItemInput {
        product_id: Some(id.into()),
        code: None,
        name: None,
        qty_milli: 1_000,
        price_override_cents: None,
        discount: None,
        unit: None,
    };
    let input = QuoteCartInput {
        items: vec![renglon(&chico), renglon(&grande)],
        cart_discount: Some(QuoteDiscountInput {
            percent: None,
            amount_cents: Some(10_099),
        }),
        customer_id: None,
    };
    let error = quote_cart(&store.conn, &input, store.clock.now_ms())
        .unwrap_err()
        .to_string();
    assert!(error.contains("cero o menos"), "{error}");
}

// R21
#[test]
fn el_reparto_del_descuento_a_la_venta_no_puede_dejar_un_renglon_en_cero_al_cobrar() {
    let (mut store, _) = tienda();
    let (chico, grande) = dos_renglones(&mut store);
    let renglon = |id: &str, price: i64| SaleItemInput {
        product_id: Some(id.into()),
        qty_milli: 1_000,
        unit_price_cents: price,
        ..SaleItemInput::default()
    };
    let error = create_sale(
        &owner(),
        &mut store,
        SaleInput {
            items: vec![renglon(&chico, 100), renglon(&grande, 10_000)],
            payment_method: "efectivo".into(),
            paid_cents: 1,
            payments: Some(vec![PaymentPartInput {
                method: "efectivo".into(),
                amount_cents: 1,
                reference: None,
            }]),
            discount_cents: 10_099,
            ..SaleInput::default()
        },
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("cero o menos"), "{error}");
}
