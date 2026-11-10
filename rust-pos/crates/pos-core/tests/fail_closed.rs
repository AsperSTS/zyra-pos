//! Si la base de datos falla al revisar una condición de seguridad, la operación se rechaza
//! (no se da por buena). Se provoca el fallo borrando la tabla que se consulta.

use pos_core::auth::{Actor, Role};
use pos_core::dto::{CreateOrderInput, OrderItemInput};
use pos_core::ops::{cancel_sale, create_order, create_sale, upsert_customer, CustomerInput};
use pos_core::ops::{PaymentPartInput, SaleInput, SaleItemInput};
use pos_core::Store;

fn dueno() -> Actor {
    let now = pos_core::now_ms();
    Actor::new("usr-owner", "Dueño", Role::Owner, now).with_step_up(now)
}

fn quitar_tabla(store: &Store, tabla: &str) {
    store
        .conn
        .execute(&format!("DROP TABLE {tabla}"), [])
        .unwrap();
}

fn venta() -> SaleInput {
    SaleInput {
        items: vec![SaleItemInput {
            product_id: None,
            code: None,
            name: Some("Suelto".into()),
            qty_milli: 1000,
            unit_price_cents: 1000,
            discount_cents: None,
            price_override_reason: None,
        }],
        payment_method: "efectivo".into(),
        paid_cents: 1000,
        payments: Some(vec![PaymentPartInput {
            method: "efectivo".into(),
            amount_cents: 1000,
            reference: None,
        }]),
        customer_id: None,
        note: String::new(),
        discount_cents: 0,
    }
}

#[test]
fn vender_sin_poder_revisar_si_el_equipo_esta_dado_de_baja_se_rechaza() {
    let mut store = Store::open_memory("Caja").unwrap();
    create_sale(&dueno(), &mut store, venta()).expect("con la tabla sana se vende");
    quitar_tabla(&store, "device_revocations");
    assert!(create_sale(&dueno(), &mut store, venta()).is_err());
}

#[test]
fn crear_pedido_sin_poder_revisar_si_el_equipo_esta_dado_de_baja_se_rechaza() {
    let mut store = Store::open_memory("Caja").unwrap();
    let cliente = upsert_customer(
        &dueno(),
        &mut store,
        CustomerInput {
            id: None,
            name: "Ana".into(),
            phone: None,
            note: None,
            ..Default::default()
        },
    )
    .unwrap();
    let id = cliente["id"].as_str().unwrap().to_string();
    let pedido = |id: &str| CreateOrderInput {
        kind: "special_order".into(),
        customer_id: id.to_string(),
        items: vec![OrderItemInput {
            product_id: None,
            name: "Pastel".into(),
            qty_milli: 1000,
            unit_price_cents: 40_000,
        }],
        deposit_cents: 0,
        deposit_method: None,
        due_date: None,
        note: None,
    };
    create_order(&dueno(), &mut store, pedido(&id)).expect("con la tabla sana se crea");
    quitar_tabla(&store, "device_revocations");
    assert!(create_order(&dueno(), &mut store, pedido(&id)).is_err());
}

#[test]
fn cancelar_venta_sin_poder_revisar_si_tiene_devoluciones_se_rechaza() {
    let mut store = Store::open_memory("Caja").unwrap();
    let ok = create_sale(&dueno(), &mut store, venta()).unwrap();
    let id = ok["id"].as_str().unwrap().to_string();
    quitar_tabla(&store, "sale_refunds");
    // Sin poder saber si la venta ya tiene devoluciones, no se cancela.
    assert!(cancel_sale(&dueno(), &mut store, &id, "Cliente se arrepintió").is_err());
}

#[test]
fn cotizar_sin_poder_leer_las_unidades_no_adivina_si_acepta_decimales() {
    use pos_core::ops::{quote_cart, QuoteCartInput, QuoteItemInput};
    let store = Store::open_memory("Caja").unwrap();
    let entrada = |unidad: &str| QuoteCartInput {
        items: vec![QuoteItemInput {
            product_id: None,
            code: None,
            name: Some("Queso".into()),
            qty_milli: 1_500,
            price_override_cents: Some(5_000),
            discount: None,
            unit: Some(unidad.into()),
        }],
        cart_discount: None,
        customer_id: None,
    };
    let ahora = store.clock.now_ms();
    // Con la tabla sana, el kilo acepta 1.5 y la pieza no.
    assert!(quote_cart(&store.conn, &entrada("KG"), ahora).is_ok());
    assert!(quote_cart(&store.conn, &entrada("PZA"), ahora).is_err());
    quitar_tabla(&store, "units");
    // Sin poder leerla, no se supone nada: se rechaza en vez de aceptar decimales «por si acaso».
    assert!(quote_cart(&store.conn, &entrada("KG"), ahora).is_err());
}
