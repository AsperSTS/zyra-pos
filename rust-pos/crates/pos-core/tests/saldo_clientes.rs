//! El saldo que ve el dueño (lista de clientes y estado de cuenta) después de fiar y devolver.
//! `returns.rs` revisa la tabla de ajustes; esta prueba revisa la cifra que llega a la pantalla,
//! donde un ajuste con el signo cambiado inflaría la deuda (R33, R41–R46).

use pos_core::auth::{Actor, Role};
use pos_core::ops::{
    add_credit_payment, add_payment, cancel_sale, create_sale, open_cash, register_refund,
    upsert_customer, upsert_product, CreditPaymentInput, CustomerInput, ProductInput,
    RefundItemInput, RegisterRefundInput, SaleInput, SaleItemInput, PAYMENT_CASH, PAYMENT_CREDIT,
};
use pos_core::queries::{customer_statement, list_credits, list_customers, sale_for_return};
use pos_core::store::Store;
use pos_core::Clock;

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

// O4, R41-R46: list_customers calcula los saldos en una pasada y coincide con customer_statement.
#[test]
#[allow(deprecated)]
fn lista_de_clientes_coincide_con_estado_de_cuenta_para_multiples_clientes() {
    let clock = std::sync::Arc::new(pos_core::clock::FixedClock::new(1_767_225_600_000));
    let mut store = Store::open_memory_with_clock("Tienda", clock.clone()).unwrap();
    let actor = || {
        let now = clock.now_ms();
        Actor::new("usr-owner", "Dueño", Role::Owner, now).with_step_up(now)
    };
    open_cash(&actor(), &mut store, 50_000, "Apertura").unwrap();

    let prod = upsert_product(
        &actor(),
        &mut store,
        ProductInput {
            name: "Playera".into(),
            price_cents: 5_000,
            initial_stock_milli: Some(50_000),
            ..ProductInput::default()
        },
    )
    .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    let mk_cust = |s: &mut Store, nombre: &str, tel: &str| -> String {
        upsert_customer(
            &actor(),
            s,
            CustomerInput {
                name: nombre.into(),
                phone: Some(tel.into()),
                ..CustomerInput::default()
            },
        )
        .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    };

    let c_cred = mk_cust(&mut store, "Ana Ávila", "5551001");
    let c_legacy = mk_cust(&mut store, "Beto López", "5551002");
    let c_loan = mk_cust(&mut store, "Carlos Zúñiga", "5551003");
    let c_cancelled = mk_cust(&mut store, "Diana Cancelada", "5551004");
    let c_zero = mk_cust(&mut store, "Álvaro Cero", "5551005");

    // 1. Cliente con crédito + abono + ajuste por devolución + venta contado + venta cancelada.
    clock.advance(1_000);
    let venta_cred = create_sale(
        &actor(),
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod.clone()),
                qty_milli: 2_000,
                unit_price_cents: 5_000,
                ..SaleItemInput::default()
            }],
            payment_method: PAYMENT_CREDIT.into(),
            customer_id: Some(c_cred.clone()),
            ..SaleInput::default()
        },
    )
    .unwrap();
    let venta_cred_id = venta_cred["id"].as_str().unwrap().to_string();
    let cred_id = list_credits(&store.conn, Some(&c_cred), clock.now_ms()).unwrap()[0]["creditId"]
        .as_str()
        .unwrap()
        .to_string();

    clock.advance(1_000);
    add_credit_payment(
        &actor(),
        &mut store,
        CreditPaymentInput {
            credit_id: cred_id,
            amount_cents: 2_500,
            method: Some(PAYMENT_CASH.into()),
            note: None,
        },
    )
    .unwrap();

    clock.advance(1_000);
    let line_id = sale_for_return(&store.conn, &venta_cred_id).unwrap()["lines"][0]["saleItemId"]
        .as_str()
        .unwrap()
        .to_string();
    register_refund(
        &actor(),
        &mut store,
        RegisterRefundInput {
            sale_id: venta_cred_id,
            items: vec![RefundItemInput {
                sale_item_id: line_id,
                qty_milli: 1_000,
                restock: true,
            }],
            reason: "Ajuste parcial".into(),
            reason_code: None,
            method: None,
        },
    )
    .unwrap();

    clock.advance(1_000);
    let last_cred_sale_at = clock.now_ms();
    create_sale(
        &actor(),
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod.clone()),
                qty_milli: 1_000,
                unit_price_cents: 5_000,
                ..SaleItemInput::default()
            }],
            payment_method: PAYMENT_CASH.into(),
            paid_cents: 5_000,
            customer_id: Some(c_cred.clone()),
            ..SaleInput::default()
        },
    )
    .unwrap();

    clock.advance(1_000);
    let cancel_cred = create_sale(
        &actor(),
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod.clone()),
                qty_milli: 1_000,
                unit_price_cents: 5_000,
                ..SaleItemInput::default()
            }],
            payment_method: PAYMENT_CASH.into(),
            paid_cents: 5_000,
            customer_id: Some(c_cred.clone()),
            ..SaleInput::default()
        },
    )
    .unwrap();
    cancel_sale(
        &actor(),
        &mut store,
        cancel_cred["id"].as_str().unwrap(),
        "Cancelada de prueba",
    )
    .unwrap();

    // 2. Cliente con fiado legado (sin fila en `credits`) + abono legado (`payments`) + cancelada.
    clock.advance(1_000);
    let legacy_sale_at = clock.now_ms();
    store
        .conn
        .execute(
            "INSERT INTO sales (id, folio, sale_number, device_id, customer_id, created_at,
                                subtotal_cents, total_cents, payment_method, status)
             VALUES ('legacy-s1', 'LEG-00001', 1, 'dev', ?1, ?2, 8000, 8000, 'fiado', 'cerrada'),
                    ('legacy-s2', 'LEG-00002', 2, 'dev', ?1, ?3, 5000, 5000, 'fiado', 'cerrada')",
            rusqlite::params![c_legacy, legacy_sale_at, legacy_sale_at + 500],
        )
        .unwrap();
    store
        .conn
        .execute(
            "INSERT INTO sale_cancellations (sale_id, cancel_id, reason, restored_stock, created_at, device_id)
             VALUES ('legacy-s2', 'can-leg-2', 'Cancelada', 1, ?1, 'dev')",
            rusqlite::params![legacy_sale_at + 600],
        )
        .unwrap();
    add_payment(
        &actor(),
        &mut store,
        &c_legacy,
        1_500,
        PAYMENT_CASH,
        "Abono legado",
    )
    .unwrap();

    // 3. Cliente con préstamo legado (`loans`) + abono a préstamo (`loan_payments`).
    clock.advance(1_000);
    let loan = pos_core::ops::grant_loan(
        &actor(),
        &mut store,
        &c_loan,
        12_000,
        None,
        "Préstamo",
        false,
    )
    .unwrap();
    pos_core::ops::add_loan_payment(
        &actor(),
        &mut store,
        loan["id"].as_str().unwrap(),
        3_000,
        PAYMENT_CASH,
        "Abono préstamo",
        false,
    )
    .unwrap();

    // 4. Cliente únicamente con venta cancelada.
    clock.advance(1_000);
    let v_canc = create_sale(
        &actor(),
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod),
                qty_milli: 1_000,
                unit_price_cents: 5_000,
                ..SaleItemInput::default()
            }],
            payment_method: PAYMENT_CASH.into(),
            paid_cents: 5_000,
            customer_id: Some(c_cancelled.clone()),
            ..SaleInput::default()
        },
    )
    .unwrap();
    cancel_sale(
        &actor(),
        &mut store,
        v_canc["id"].as_str().unwrap(),
        "No la quiso",
    )
    .unwrap();

    let lista = list_customers(&store.conn, "").unwrap();
    let orden_ids: Vec<&str> = lista.iter().map(|c| c["id"].as_str().unwrap()).collect();
    assert_eq!(
        orden_ids,
        vec![
            c_loan.as_str(),
            c_legacy.as_str(),
            c_cred.as_str(),
            c_zero.as_str(),
            c_cancelled.as_str(),
        ],
        "orden esperado: saldo descendente y luego nombre COLLATE ES"
    );

    let fila = |id: &str| lista.iter().find(|c| c["id"] == id).unwrap();

    // Ana: 10_000 - 2_500 - 5_000 = 2_500 (la devolución de 1 pieza de 5_000 ajusta -5_000).
    assert_eq!(fila(&c_cred)["balance_cents"], 2_500);
    assert_eq!(fila(&c_cred)["last_sale"], last_cred_sale_at);
    // Beto (fiado legado sin `credits`): 8_000 - 1_500 = 6_500.
    assert_eq!(fila(&c_legacy)["balance_cents"], 6_500);
    assert_eq!(fila(&c_legacy)["last_sale"], legacy_sale_at);
    // Carlos: 12_000 - 3_000 = 9_000.
    assert_eq!(fila(&c_loan)["balance_cents"], 9_000);
    assert!(fila(&c_loan)["last_sale"].is_null());
    // Diana y Álvaro: 0.
    assert_eq!(fila(&c_cancelled)["balance_cents"], 0);
    assert!(fila(&c_cancelled)["last_sale"].is_null());
    assert_eq!(fila(&c_zero)["balance_cents"], 0);
    assert!(fila(&c_zero)["last_sale"].is_null());

    // Todos los clientes con tablas estándar coinciden con `customer_statement`.
    for cid in [&c_cred, &c_loan, &c_cancelled, &c_zero] {
        let st = customer_statement(&store.conn, cid).unwrap();
        assert_eq!(
            fila(cid)["balance_cents"],
            st["balanceCents"],
            "cliente {cid}"
        );
    }

    // Filtro por búsqueda conserva saldo exacto.
    let filtrada = list_customers(&store.conn, "carlos").unwrap();
    assert_eq!(filtrada.len(), 1);
    assert_eq!(filtrada[0]["id"], c_loan);
    assert_eq!(filtrada[0]["balance_cents"], 9_000);
}
