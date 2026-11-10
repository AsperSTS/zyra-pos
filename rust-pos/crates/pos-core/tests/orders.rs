//! Pruebas de apartados y encargos (R68–R70, D11).

use pos_core::auth::{Actor, Role};
use pos_core::dto::{
    AddDepositInput, CancelOrderInput, CreateOrderInput, DeliverOrderInput, OrderItemInput,
};
use pos_core::ops::{
    add_deposit, cancel_order, create_order, deliver_order, mark_ready, open_cash, upsert_customer,
    upsert_product, CustomerInput, ProductInput,
};
use pos_core::queries::{
    cash_status, get_available_stock, get_current_stock, get_order, list_orders_due_today,
};
use pos_core::Store;

fn owner_actor() -> Actor {
    let now = pos_core::now_ms();
    Actor::new("usr-owner", "Dueño", Role::Owner, now).with_step_up(now)
}

fn cashier_actor() -> Actor {
    let now = pos_core::now_ms();
    Actor::new("usr-cajero", "Cajero", Role::Cashier, now)
}

fn setup_store_and_customer() -> (Store, String) {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();
    let cust = upsert_customer(
        &owner,
        &mut store,
        CustomerInput {
            id: None,
            name: "María López".into(),
            phone: Some("5551234567".into()),
            note: Some("Cliente frecuente".into()),
            tax_id: None,
            tax_name: None,
            tax_zip: None,
            tax_regime: None,
        },
    )
    .unwrap();
    let cust_id = cust["id"].as_str().unwrap().to_string();
    (store, cust_id)
}

fn add_catalog_product(
    store: &mut Store,
    name: &str,
    price_cents: i64,
    stock_units: i64,
) -> String {
    let p = upsert_product(
        &owner_actor(),
        store,
        ProductInput {
            id: None,
            barcode: Some("123456".into()),
            internal_code: None,
            name: name.into(),
            category: Some("General".into()),
            price_cents,
            cost_cents: Some(price_cents / 2),
            unit: Some("PIEZA".into()),
            stock_min_milli: Some(1000),
            active: Some(true),
            barcodes: None,
            initial_stock_milli: Some(stock_units * 1000),
            sat_key: None,
            sat_unit: None,
        },
    )
    .unwrap();
    p["id"].as_str().unwrap().to_string()
}

// T7.1 / R69: Entregable: encargo sin anticipo → listo → entregado crea una venta con el total correcto y la caja cuadra
#[test]
fn encargo_sin_anticipo_listo_entregado_crea_venta_total_correcto_y_caja_cuadra() {
    let (mut store, cust_id) = setup_store_and_customer();
    let cashier = cashier_actor();

    // 1. Abrir caja con $1000 de fondo
    open_cash(&cashier, &mut store, 100_000, "Turno matutino").unwrap();

    // 2. Crear encargo especial sin anticipo ($0)
    let order = create_order(
        &cashier,
        &mut store,
        CreateOrderInput {
            kind: "special_order".into(),
            customer_id: cust_id.clone(),
            items: vec![OrderItemInput {
                product_id: None,
                name: "Pastel personalizado 3 leches".into(),
                qty_milli: 1000,
                unit_price_cents: 50_000,
            }],
            deposit_cents: 0,
            deposit_method: None,
            due_date: Some(pos_core::now_ms() + 86_400_000),
            note: Some("Con dedicatoria 'Feliz Cumpleaños'".into()),
        },
    )
    .unwrap();

    assert_eq!(order.status, "pending");
    assert_eq!(order.total_cents, 50_000);
    assert_eq!(order.deposit_cents, 0);
    assert_eq!(order.balance_cents, 50_000);

    // 3. Marcar listo
    mark_ready(&cashier, &mut store, &order.id, Some("En vitrina".into())).unwrap();
    let ready_ord = get_order(&store.conn, &order.id).unwrap().unwrap();
    assert_eq!(ready_ord.status, "ready");

    // 4. Entregar liquidando en efectivo
    let res = deliver_order(
        &cashier,
        &mut store,
        DeliverOrderInput {
            order_id: order.id.clone(),
            payment_method: "efectivo".into(),
            payments: None,
            paid_cents: Some(50_000),
            note: Some("Entregado a cliente".into()),
        },
    )
    .unwrap();

    let delivered_ord = get_order(&store.conn, &order.id).unwrap().unwrap();
    assert_eq!(delivered_ord.status, "delivered");
    assert!(delivered_ord.sale_id.is_some());
    assert_eq!(res["totalCents"], 50_000);

    // 5. Verificar que la caja cuadra: $1000 apertura + $500 cobrados = $1500
    let c_status = cash_status(&store.conn, &store.device_id).unwrap();
    assert_eq!(c_status["expected_cents"], 150_000);
}

// R68: Apartado reserva inventario en disponible; liquidación descuenta stock
#[test]
fn apartado_reserva_inventario_en_disponible_y_entrega_descuenta_stock() {
    let (mut store, cust_id) = setup_store_and_customer();
    let cashier = cashier_actor();
    let prod_id = add_catalog_product(&mut store, "Mochila escolar", 30_000, 10);

    // Inicialmente disponible = 10
    assert_eq!(get_current_stock(&store.conn, &prod_id).unwrap(), 10_000);
    assert_eq!(get_available_stock(&store.conn, &prod_id).unwrap(), 10_000);

    open_cash(&cashier, &mut store, 50_000, "Apertura").unwrap();

    // Apartar 4 piezas con anticipo de $400 en efectivo (R70)
    let order = create_order(
        &cashier,
        &mut store,
        CreateOrderInput {
            kind: "layaway".into(),
            customer_id: cust_id.clone(),
            items: vec![OrderItemInput {
                product_id: Some(prod_id.clone()),
                name: "Mochila escolar".into(),
                qty_milli: 4_000,
                unit_price_cents: 30_000,
            }],
            deposit_cents: 40_000,
            deposit_method: Some("efectivo".into()),
            due_date: Some(pos_core::now_ms() + 7 * 86_400_000),
            note: None,
        },
    )
    .unwrap();

    // R68: Stock físico = 10, pero disponible = 6
    assert_eq!(get_current_stock(&store.conn, &prod_id).unwrap(), 10_000);
    assert_eq!(get_available_stock(&store.conn, &prod_id).unwrap(), 6_000);

    // Intentar apartar 7 piezas debe fallar (solo hay 6 disponibles)
    let err = create_order(
        &cashier,
        &mut store,
        CreateOrderInput {
            kind: "layaway".into(),
            customer_id: cust_id.clone(),
            items: vec![OrderItemInput {
                product_id: Some(prod_id.clone()),
                name: "Mochila escolar".into(),
                qty_milli: 7_000,
                unit_price_cents: 30_000,
            }],
            deposit_cents: 0,
            deposit_method: None,
            due_date: None,
            note: None,
        },
    );
    assert!(err.is_err());

    // R70: Caja recibió $400 de anticipo -> 500 + 400 = 900
    let c1 = cash_status(&store.conn, &store.device_id).unwrap();
    assert_eq!(c1["expected_cents"], 90_000);

    // Liquidar pedido pagando los $800 restantes en efectivo
    deliver_order(
        &cashier,
        &mut store,
        DeliverOrderInput {
            order_id: order.id,
            payment_method: "efectivo".into(),
            payments: None,
            paid_cents: Some(80_000),
            note: None,
        },
    )
    .unwrap();

    // Al entregarse, el stock físico baja a 6 y disponible sigue en 6 (ya no reservado)
    assert_eq!(get_current_stock(&store.conn, &prod_id).unwrap(), 6_000);
    assert_eq!(get_available_stock(&store.conn, &prod_id).unwrap(), 6_000);

    // Caja: 900 + 800 = 1700
    let c2 = cash_status(&store.conn, &store.device_id).unwrap();
    assert_eq!(c2["expected_cents"], 170_000);
}

// R68 / D11: Cancelación con devolución de anticipo en efectivo por omisión restaura disponible y descuenta de caja
#[test]
fn cancelacion_apartado_devuelve_anticipo_en_efectivo_por_omision() {
    let (mut store, cust_id) = setup_store_and_customer();
    let cashier = cashier_actor();
    let prod_id = add_catalog_product(&mut store, "Reloj de pared", 20_000, 5);

    open_cash(&cashier, &mut store, 50_000, "Caja").unwrap();

    let order = create_order(
        &cashier,
        &mut store,
        CreateOrderInput {
            kind: "layaway".into(),
            customer_id: cust_id.clone(),
            items: vec![OrderItemInput {
                product_id: Some(prod_id.clone()),
                name: "Reloj de pared".into(),
                qty_milli: 2_000,
                unit_price_cents: 20_000,
            }],
            deposit_cents: 15_000,
            deposit_method: Some("efectivo".into()),
            due_date: None,
            note: None,
        },
    )
    .unwrap();

    assert_eq!(get_available_stock(&store.conn, &prod_id).unwrap(), 3_000);
    assert_eq!(
        cash_status(&store.conn, &store.device_id).unwrap()["expected_cents"],
        65_000
    );

    // Cancelar con devolución en efectivo (opción por omisión D11)
    cancel_order(
        &cashier,
        &mut store,
        CancelOrderInput {
            order_id: order.id.clone(),
            refund_cash: true,
            reason: "Cliente desistió de la compra".into(),
        },
    )
    .unwrap();

    let cancelled = get_order(&store.conn, &order.id).unwrap().unwrap();
    assert_eq!(cancelled.status, "cancelled");

    // R68: Disponible vuelve a 5
    assert_eq!(get_available_stock(&store.conn, &prod_id).unwrap(), 5_000);

    // Caja: 650 - 150 = 500
    let c = cash_status(&store.conn, &store.device_id).unwrap();
    assert_eq!(c["expected_cents"], 50_000);
}

// R68 / D11: Cancelación con saldo a favor no saca efectivo de caja y crea saldo a favor para el cliente
#[test]
fn cancelacion_apartado_con_saldo_a_favor_cliente() {
    let (mut store, cust_id) = setup_store_and_customer();
    let cashier = cashier_actor();
    let prod_id = add_catalog_product(&mut store, "Juguete educativo", 10_000, 8);

    open_cash(&cashier, &mut store, 40_000, "Caja").unwrap();

    let order = create_order(
        &cashier,
        &mut store,
        CreateOrderInput {
            kind: "layaway".into(),
            customer_id: cust_id.clone(),
            items: vec![OrderItemInput {
                product_id: Some(prod_id.clone()),
                name: "Juguete educativo".into(),
                qty_milli: 1_000,
                unit_price_cents: 10_000,
            }],
            deposit_cents: 5_000,
            deposit_method: Some("efectivo".into()),
            due_date: None,
            note: None,
        },
    )
    .unwrap();

    // Cancelar dejando el dinero como saldo a favor
    cancel_order(
        &cashier,
        &mut store,
        CancelOrderInput {
            order_id: order.id.clone(),
            refund_cash: false,
            reason: "Se queda a cuenta de otra compra".into(),
        },
    )
    .unwrap();

    // Efectivo en caja no se retira: sigue en $450
    let c = cash_status(&store.conn, &store.device_id).unwrap();
    assert_eq!(c["expected_cents"], 45_000);

    // Cliente tiene saldo a favor en créditos
    let credits =
        pos_core::queries::list_credits(&store.conn, Some(&cust_id), pos_core::now_ms()).unwrap();
    assert_eq!(credits.len(), 1);
    assert_eq!(credits[0]["downPaymentCents"], 5_000);
    assert_eq!(credits[0]["saldoAFavorCents"], 5_000);
}

// R70: Abonos adicionales se registran y entran a la caja
#[test]
fn abonos_adicionales_se_acumulan_y_entran_a_caja() {
    let (mut store, cust_id) = setup_store_and_customer();
    let cashier = cashier_actor();

    open_cash(&cashier, &mut store, 20_000, "Caja").unwrap();

    let order = create_order(
        &cashier,
        &mut store,
        CreateOrderInput {
            kind: "special_order".into(),
            customer_id: cust_id,
            items: vec![OrderItemInput {
                product_id: None,
                name: "Bordado a mano".into(),
                qty_milli: 1_000,
                unit_price_cents: 80_000,
            }],
            deposit_cents: 20_000,
            deposit_method: Some("efectivo".into()),
            due_date: None,
            note: None,
        },
    )
    .unwrap();

    // Abono adicional de $300 en efectivo
    add_deposit(
        &cashier,
        &mut store,
        AddDepositInput {
            order_id: order.id.clone(),
            amount_cents: 30_000,
            method: "efectivo".into(),
            note: Some("Segundo abono".into()),
        },
    )
    .unwrap();

    let ord = get_order(&store.conn, &order.id).unwrap().unwrap();
    assert_eq!(ord.deposit_cents, 50_000);
    assert_eq!(ord.balance_cents, 30_000);
    assert_eq!(ord.deposits.len(), 1);

    // Caja: 200 apertura + 200 anticipo inicial + 300 abono = 700
    let c = cash_status(&store.conn, &store.device_id).unwrap();
    assert_eq!(c["expected_cents"], 70_000);
}

// Filtro de pedidos que vencen hoy
#[test]
fn pedidos_que_vencen_hoy_se_filtran_correctamente() {
    let (mut store, cust_id) = setup_store_and_customer();
    let cashier = cashier_actor();
    let now = pos_core::now_ms();
    let day_start = now - 1000;
    let day_end = now + 86_400_000 - 1000;

    create_order(
        &cashier,
        &mut store,
        CreateOrderInput {
            kind: "special_order".into(),
            customer_id: cust_id.clone(),
            items: vec![OrderItemInput {
                product_id: None,
                name: "Pedido hoy".into(),
                qty_milli: 1_000,
                unit_price_cents: 10_000,
            }],
            deposit_cents: 0,
            deposit_method: None,
            due_date: Some(now + 3_600_000), // En 1 hora
            note: None,
        },
    )
    .unwrap();

    create_order(
        &cashier,
        &mut store,
        CreateOrderInput {
            kind: "special_order".into(),
            customer_id: cust_id,
            items: vec![OrderItemInput {
                product_id: None,
                name: "Pedido semana que entra".into(),
                qty_milli: 1_000,
                unit_price_cents: 10_000,
            }],
            deposit_cents: 0,
            deposit_method: None,
            due_date: Some(now + 7 * 86_400_000),
            note: None,
        },
    )
    .unwrap();

    let due_today = list_orders_due_today(&store.conn, day_start, day_end).unwrap();
    assert_eq!(due_today.len(), 1);
    assert_eq!(due_today[0].items[0].name, "Pedido hoy");
}

#[test]
fn pedido_invalido_explica_el_motivo_en_espanol() {
    let (mut store, cust_id) = setup_store_and_customer();
    let owner = owner_actor();
    let prod_id = add_catalog_product(&mut store, "Mochila escolar", 30_000, 3);
    let mut intentar =
        |tipo: &str, producto: Option<&str>, cantidad: i64, precio: i64, anticipo: i64| {
            create_order(
                &owner,
                &mut store,
                CreateOrderInput {
                    kind: tipo.into(),
                    customer_id: cust_id.clone(),
                    items: vec![OrderItemInput {
                        product_id: producto.map(Into::into),
                        name: "Mochila escolar".into(),
                        qty_milli: cantidad,
                        unit_price_cents: precio,
                    }],
                    deposit_cents: anticipo,
                    deposit_method: None,
                    due_date: None,
                    note: None,
                },
            )
            .map(|_| ())
            .unwrap_err()
            .to_string()
        };

    assert!(intentar("regalo", Some(&prod_id), 1_000, 100, 0).contains("Tipo de pedido no válido"));
    assert!(intentar("layaway", Some(&prod_id), 0, 100, 0).contains("cantidad debe ser mayor"));
    assert!(intentar("layaway", Some(&prod_id), 1_000, 0, 0).contains("precio debe ser mayor"));
    assert!(intentar("layaway", None, 1_000, 100, 0).contains("requieren seleccionar un producto"));
    assert!(intentar("layaway", Some(&prod_id), 5_000, 100, 0)
        .contains("(disponible: 3, solicitado: 5)"));
    assert!(intentar("layaway", Some(&prod_id), 1_000, 100, 101).contains("anticipo no puede"));
    assert!(intentar("layaway", Some(&prod_id), 1_000, 100, -1).contains("anticipo no puede"));
}
