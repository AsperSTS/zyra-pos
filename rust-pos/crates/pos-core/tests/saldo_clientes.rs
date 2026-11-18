//! El saldo que ve el dueño (lista de clientes y estado de cuenta) después de fiar y devolver.
//! `returns.rs` revisa la tabla de ajustes; esta prueba revisa la cifra que llega a la pantalla,
//! donde un ajuste con el signo cambiado inflaría la deuda (R33, R41–R46).

use pos_core::auth::{Actor, Role};
use pos_core::ops::{
    create_sale, register_refund, upsert_customer, upsert_product, CustomerInput, ProductInput,
    RefundItemInput, RegisterRefundInput, SaleInput, SaleItemInput, PAYMENT_CREDIT,
};
use pos_core::queries::{customer_statement, list_customers, sale_for_return};
use pos_core::store::Store;

fn dueno() -> Actor {
    let now = pos_core::now_ms();
    Actor::new("usr-owner", "Dueño", Role::Owner, now).with_step_up(now)
}

/// Saldo del cliente en la lista de clientes y en su estado de cuenta, que deben coincidir.
fn saldo(store: &Store, customer: &str) -> i64 {
    let lista = list_customers(&store.conn, "")
        .unwrap()
        .into_iter()
        .find(|c| c["id"] == customer)
        .unwrap()["balance_cents"]
        .as_i64()
        .unwrap();
    let estado = customer_statement(&store.conn, customer).unwrap()["balanceCents"]
        .as_i64()
        .unwrap();
    assert_eq!(
        lista, estado,
        "la lista y el estado de cuenta deben dar el mismo saldo"
    );
    lista
}

// R33
#[test]
fn devolver_parte_de_una_venta_a_fiado_baja_el_saldo_que_ve_el_dueno() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let producto = upsert_product(
        &dueno(),
        &mut store,
        ProductInput {
            name: "Calcetas".into(),
            price_cents: 5_000,
            initial_stock_milli: Some(10_000),
            ..ProductInput::default()
        },
    )
    .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let cliente = upsert_customer(
        &dueno(),
        &mut store,
        CustomerInput {
            name: "Cliente de prueba".into(),
            ..CustomerInput::default()
        },
    )
    .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    // Dos pares a fiado: debe $100.00.
    let venta = create_sale(
        &dueno(),
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(producto),
                qty_milli: 2_000,
                unit_price_cents: 5_000,
                ..SaleItemInput::default()
            }],
            payment_method: PAYMENT_CREDIT.into(),
            customer_id: Some(cliente.clone()),
            ..SaleInput::default()
        },
    )
    .unwrap();
    let venta_id = venta["id"].as_str().unwrap();
    assert_eq!(saldo(&store, &cliente), 10_000);

    // Devuelve un par: la deuda baja a $50.00, no sube a $150.00.
    let renglon = sale_for_return(&store.conn, venta_id).unwrap()["lines"][0]["saleItemId"]
        .as_str()
        .unwrap()
        .to_string();
    register_refund(
        &dueno(),
        &mut store,
        RegisterRefundInput {
            sale_id: venta_id.into(),
            items: vec![RefundItemInput {
                sale_item_id: renglon,
                qty_milli: 1_000,
                restock: true,
            }],
            reason: "Talla equivocada".into(),
            reason_code: None,
            method: None,
        },
    )
    .unwrap();
    assert_eq!(saldo(&store, &cliente), 5_000);
}
