//! Pruebas de ventas, pagos mixtos, cotización de carrito, descuentos y cancelación (R18–R30, R58).
//! Casos mínimos obligatorios de T2.3 y T2.4 definidos en PLAN_MIGRACION.md.

use pos_core::auth::{Actor, Role};
use pos_core::ops::{
    cancel_sale, create_sale, get_pending_cart, quote_cart, save_pending_cart, upsert_customer,
    upsert_product, CustomerInput, PaymentPartInput, ProductInput, QuoteCartInput,
    QuoteDiscountInput, QuoteItemInput, SaleInput, SaleItemInput, PAYMENT_CARD, PAYMENT_CASH,
    PAYMENT_CREDIT, PAYMENT_TRANSFER,
};
use pos_core::queries::{get_current_stock, get_sale};
use pos_core::Store;

fn owner_actor() -> Actor {
    let now = pos_core::now_ms();
    Actor::new("usr-owner", "Dueño", Role::Owner, now).with_step_up(now)
}

fn cashier_actor() -> Actor {
    let now = pos_core::now_ms();
    Actor::new("usr-cajero", "Cajero", Role::Cashier, now)
}

fn sample_prod(name: &str, barcode: &str, price_cents: i64, stock_units: i64) -> ProductInput {
    ProductInput {
        id: None,
        barcode: Some(barcode.to_string()),
        internal_code: None,
        name: name.to_string(),
        category: Some("General".to_string()),
        price_cents,
        cost_cents: Some(price_cents / 2),
        unit: Some("PIEZA".to_string()),
        stock_min_milli: Some(1000),
        active: Some(true),
        barcodes: None,
        initial_stock_milli: Some(stock_units * 1000),
        sat_key: None,
        sat_unit: None,
    }
}

// R23: Total $150 con $100 transferencia + $100 efectivo -> cambio $50
#[test]
fn pagos_mixtos_efectivo_y_transferencia_con_cambio() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let cashier = cashier_actor();

    let p = upsert_product(
        &owner_actor(),
        &mut store,
        sample_prod("Playera", "1001", 15000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    let res = create_sale(
        &cashier,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 15000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 20000,
            payments: Some(vec![
                PaymentPartInput {
                    method: PAYMENT_TRANSFER.to_string(),
                    amount_cents: 10000,
                    reference: Some("TRANS-123".to_string()),
                },
                PaymentPartInput {
                    method: PAYMENT_CASH.to_string(),
                    amount_cents: 10000,
                    reference: None,
                },
            ]),
            customer_id: None,
            note: String::new(),
            discount_cents: 0,
        },
    )
    .unwrap();

    assert_eq!(res["total_cents"], 15000);
    assert_eq!(res["paid_cents"], 20000);
    assert_eq!(res["change_cents"], 5000);

    let sale_id = res["id"].as_str().unwrap();
    let sale = get_sale(&store.conn, sale_id).unwrap().unwrap();
    let pays = sale["payments"].as_array().unwrap();
    assert_eq!(pays.len(), 2);
    assert_eq!(pays[0]["method"], "transferencia");
    assert_eq!(pays[0]["amount_cents"], 10000);
    assert_eq!(pays[1]["method"], "efectivo");
    assert_eq!(pays[1]["amount_cents"], 10000);
}

// R23: $200 transferencia sobre $150 -> error
#[test]
fn pagos_mixtos_transferencia_mayor_al_total_es_rechazada() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let cashier = cashier_actor();

    let p = upsert_product(
        &owner_actor(),
        &mut store,
        sample_prod("Playera", "1001", 15000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    let err = create_sale(
        &cashier,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 15000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: PAYMENT_TRANSFER.to_string(),
            paid_cents: 20000,
            payments: Some(vec![PaymentPartInput {
                method: PAYMENT_TRANSFER.to_string(),
                amount_cents: 20000,
                reference: None,
            }]),
            customer_id: None,
            note: String::new(),
            discount_cents: 0,
        },
    )
    .unwrap_err();

    assert!(err.to_string().contains("no pueden superar el total"));
}

// R23, R24: $50 fiado + $100 efectivo sin cliente -> error
#[test]
fn pagos_mixtos_con_fiado_sin_cliente_da_error() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let cashier = cashier_actor();

    let p = upsert_product(
        &owner_actor(),
        &mut store,
        sample_prod("Playera", "1001", 15000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    let err = create_sale(
        &cashier,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 15000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 15000,
            payments: Some(vec![
                PaymentPartInput {
                    method: PAYMENT_CREDIT.to_string(),
                    amount_cents: 5000,
                    reference: None,
                },
                PaymentPartInput {
                    method: PAYMENT_CASH.to_string(),
                    amount_cents: 10000,
                    reference: None,
                },
            ]),
            customer_id: None,
            note: String::new(),
            discount_cents: 0,
        },
    )
    .unwrap_err();

    assert!(err.to_string().contains("nombre del cliente"));
}

// R23, R24: $50 fiado + $100 efectivo con cliente -> crédito de $50
#[test]
fn pagos_mixtos_con_fiado_y_cliente_abre_credito_por_monto_exacto() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();
    let cashier = cashier_actor();

    let p = upsert_product(
        &owner,
        &mut store,
        sample_prod("Playera", "1001", 15000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    let cust = upsert_customer(
        &owner,
        &mut store,
        CustomerInput {
            id: None,
            name: "María López".to_string(),
            phone: Some("5551234567".to_string()),
            note: None,
            ..Default::default()
        },
    )
    .unwrap();
    let cust_id = cust["id"].as_str().unwrap();

    let res = create_sale(
        &cashier,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 15000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 15000,
            payments: Some(vec![
                PaymentPartInput {
                    method: PAYMENT_CREDIT.to_string(),
                    amount_cents: 5000,
                    reference: None,
                },
                PaymentPartInput {
                    method: PAYMENT_CASH.to_string(),
                    amount_cents: 10000,
                    reference: None,
                },
            ]),
            customer_id: Some(cust_id.to_string()),
            note: String::new(),
            discount_cents: 0,
        },
    )
    .unwrap();

    assert_eq!(res["total_cents"], 15000);
    assert_eq!(res["change_cents"], 0);

    // R24: Se abrió el crédito en la misma transacción atómica
    let (credit_cust, credit_sale, credit_principal): (String, String, i64) = store
        .conn
        .query_row(
            "SELECT customer_id, sale_id, principal_cents FROM credits WHERE sale_id = ?1",
            rusqlite::params![res["id"].as_str().unwrap()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(credit_cust, cust_id);
    assert_eq!(credit_sale, res["id"].as_str().unwrap());
    assert_eq!(credit_principal, 5000);
}

// R3, R21, R22
#[test]
fn quote_cart_reparte_descuentos_por_resto_mayor_exacto() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p1 = upsert_product(
        &owner,
        &mut store,
        sample_prod("Pantalón", "2001", 2000, 10),
    )
    .unwrap();
    let p2 = upsert_product(&owner, &mut store, sample_prod("Camisa", "2002", 1500, 10)).unwrap();

    let p1_id = p1["id"].as_str().unwrap();
    let p2_id = p2["id"].as_str().unwrap();

    // 2 pantalones ($40) + 1 camisa ($15) = $55
    // Descuento a línea 0 de $5 -> subtotal línea 0 = $35
    // Descuento al carrito de 10% sobre ($35 + $15 = $50) = $5.00 (500 centavos)
    let quote = quote_cart(
        &store.conn,
        &QuoteCartInput {
            items: vec![
                QuoteItemInput {
                    product_id: Some(p1_id.to_string()),
                    code: None,
                    name: None,
                    qty_milli: 2000,
                    price_override_cents: None,
                    discount: Some(QuoteDiscountInput {
                        percent: None,
                        amount_cents: Some(500),
                    }),
                    unit: Some("PIEZA".to_string()),
                },
                QuoteItemInput {
                    product_id: Some(p2_id.to_string()),
                    code: None,
                    name: None,
                    qty_milli: 1000,
                    price_override_cents: None,
                    discount: None,
                    unit: Some("PIEZA".to_string()),
                },
            ],
            cart_discount: Some(QuoteDiscountInput {
                percent: Some(10.0),
                amount_cents: None,
            }),
            customer_id: None,
        },
        store.clock.now_ms(),
    )
    .unwrap();

    assert_eq!(quote["grossCents"], 5500);
    assert_eq!(quote["lineDiscountCents"], 500);
    assert_eq!(quote["subtotalCents"], 5000);
    assert_eq!(quote["cartDiscountCents"], 500);
    assert_eq!(quote["totalCents"], 4500);

    let lines = quote["lines"].as_array().unwrap();
    let net_sum: i64 = lines.iter().map(|l| l["netCents"].as_i64().unwrap()).sum();
    assert_eq!(net_sum, 4500);
}

// R21
#[test]
fn quote_cart_rechaza_descuento_que_deja_linea_en_cero() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(
        &owner,
        &mut store,
        sample_prod("Pantalón", "2001", 2000, 10),
    )
    .unwrap();
    let p_id = p["id"].as_str().unwrap();

    let err = quote_cart(
        &store.conn,
        &QuoteCartInput {
            items: vec![QuoteItemInput {
                product_id: Some(p_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                price_override_cents: None,
                discount: Some(QuoteDiscountInput {
                    percent: None,
                    amount_cents: Some(2000), // descuento del 100% deja la línea en 0
                }),
                unit: None,
            }],
            cart_discount: None,
            customer_id: None,
        },
        store.clock.now_ms(),
    )
    .unwrap_err();

    assert!(err.to_string().contains("en cero o menos"));
}

// R58
#[test]
fn quote_cart_rechaza_decimales_en_unidad_pieza() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(
        &owner,
        &mut store,
        sample_prod("Pantalón", "2001", 2000, 10),
    )
    .unwrap();
    let p_id = p["id"].as_str().unwrap();

    let err = quote_cart(
        &store.conn,
        &QuoteCartInput {
            items: vec![QuoteItemInput {
                product_id: Some(p_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1500, // 1.5 piezas
                price_override_cents: None,
                discount: None,
                unit: Some("PIEZA".to_string()),
            }],
            cart_discount: None,
            customer_id: None,
        },
        store.clock.now_ms(),
    )
    .unwrap_err();

    assert!(err.to_string().contains("no acepta decimales"));
}

// R27: Carritos pendientes locales
#[test]
fn carritos_pendientes_locales_se_guardan_y_recuperan_en_cuatro_ranuras() {
    let store = Store::open_memory("Tienda").unwrap();

    let cart_data = serde_json::json!({
        "items": [{"code": "1001", "qty": 2}]
    });

    // Guardar en ranura 1
    save_pending_cart(
        &store.conn,
        1,
        "Ticket Apartado Don Juan",
        &cart_data.to_string(),
        store.clock.now_ms(),
    )
    .unwrap();

    let loaded = get_pending_cart(&store.conn, 1).unwrap().unwrap();
    assert_eq!(loaded["cartIndex"], 1);
    assert_eq!(loaded["name"], "Ticket Apartado Don Juan");
    assert_eq!(loaded["cart"]["items"][0]["code"], "1001");

    // Ranura 2 vacía
    assert_eq!(get_pending_cart(&store.conn, 2).unwrap(), None);

    // Ranura fuera de rango (0..=3) da error
    let err =
        save_pending_cart(&store.conn, 4, "Inválido", "{}", store.clock.now_ms()).unwrap_err();
    assert!(err.to_string().contains("debe ser 0 a 3"));
}

// R29, R60
#[test]
fn cancelar_venta_exige_motivo_y_step_up() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(&owner, &mut store, sample_prod("Galleta", "3001", 1000, 10)).unwrap();
    let p_id = p["id"].as_str().unwrap();

    let sale = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(p_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 1000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 1000,
            payments: None,
            customer_id: None,
            note: String::new(),
            discount_cents: 0,
        },
    )
    .unwrap();
    let sale_id = sale["id"].as_str().unwrap();

    // Sin motivo da error (R29)
    let err_no_reason = cancel_sale(&owner, &mut store, sale_id, "  ").unwrap_err();
    assert!(err_no_reason.to_string().contains("requiere un motivo"));

    // Sin step-up da error (R60)
    let stale_actor = Actor::new("usr-owner", "Dueño", Role::Owner, pos_core::now_ms());
    let err_no_stepup =
        cancel_sale(&stale_actor, &mut store, sale_id, "Cliente se arrepintió").unwrap_err();
    assert!(matches!(
        err_no_stepup,
        pos_core::error::Error::StepUpRequired
    ));
}

// R29: Cancelar revierte el stock
#[test]
fn cancelar_venta_devuelve_el_stock() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(&owner, &mut store, sample_prod("Galleta", "3001", 1000, 10)).unwrap();
    let p_id = p["id"].as_str().unwrap();

    assert_eq!(get_current_stock(&store.conn, p_id).unwrap(), 10000);

    let sale = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(p_id.to_string()),
                code: None,
                name: None,
                qty_milli: 2000,
                unit_price_cents: 1000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 2000,
            payments: None,
            customer_id: None,
            note: String::new(),
            discount_cents: 0,
        },
    )
    .unwrap();
    let sale_id = sale["id"].as_str().unwrap();

    assert_eq!(get_current_stock(&store.conn, p_id).unwrap(), 8000);

    cancel_sale(&owner, &mut store, sale_id, "Equivocación de producto").unwrap();

    assert_eq!(get_current_stock(&store.conn, p_id).unwrap(), 10000);

    let sale_row = get_sale(&store.conn, sale_id).unwrap().unwrap();
    assert_eq!(sale_row["status"], "cancelada");
    assert_eq!(sale_row["cancel_reason"], "Equivocación de producto");
}

// R30: No se puede cancelar venta a fiado
#[test]
fn no_se_puede_cancelar_venta_a_fiado() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(&owner, &mut store, sample_prod("Galleta", "3001", 1000, 10)).unwrap();
    let p_id = p["id"].as_str().unwrap();

    let cust = upsert_customer(
        &owner,
        &mut store,
        CustomerInput {
            id: None,
            name: "Don Pedro".to_string(),
            phone: Some("5551112233".to_string()),
            note: None,
            ..Default::default()
        },
    )
    .unwrap();
    let cust_id = cust["id"].as_str().unwrap();

    let sale = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(p_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 1000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: PAYMENT_CREDIT.to_string(),
            paid_cents: 1000,
            payments: None,
            customer_id: Some(cust_id.to_string()),
            note: String::new(),
            discount_cents: 0,
        },
    )
    .unwrap();
    let sale_id = sale["id"].as_str().unwrap();

    let err = cancel_sale(&owner, &mut store, sale_id, "Cancelar fiado").unwrap_err();
    assert!(err
        .to_string()
        .contains("No se puede cancelar una venta a fiado"));
}

// R19: Venta congela costo y precio
#[test]
fn venta_congela_costo_y_precio_al_momento() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(&owner, &mut store, sample_prod("Aceite", "4001", 4500, 10)).unwrap();
    let p_id = p["id"].as_str().unwrap();

    let sale = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(p_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 4500,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: PAYMENT_CARD.to_string(),
            paid_cents: 4500,
            payments: None,
            customer_id: None,
            note: String::new(),
            discount_cents: 0,
        },
    )
    .unwrap();
    let sale_id = sale["id"].as_str().unwrap();

    let detail = get_sale(&store.conn, sale_id).unwrap().unwrap();
    let item = &detail["items"][0];
    assert_eq!(item["unit_price_cents"], 4500);
    assert_eq!(item["unit_cost_cents"], 2250); // congela el costo original (4500/2)
}

// R12: Rechazar venta de producto inactivo
#[test]
fn venta_rechaza_producto_inactivo() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();
    let mut prod_input = sample_prod("Descontinuado", "9901", 1000, 5);
    prod_input.active = Some(false);
    let p = upsert_product(&owner, &mut store, prod_input).unwrap();
    let p_id = p["id"].as_str().unwrap();

    let err = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(p_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 1000,
                discount_cents: None,
                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 1000,
            payments: None,
            customer_id: None,
            note: String::new(),
            discount_cents: 0,
        },
    )
    .unwrap_err();

    assert!(err.to_string().contains("inactivo"));
}

// R19, R25: Cambio de precio exige permiso y motivo, y congela list_price_cents
#[test]
fn venta_cambio_de_precio_exige_permiso_y_motivo_y_congela_precio_lista() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();
    let cashier = cashier_actor();

    let p = upsert_product(&owner, &mut store, sample_prod("Manzana", "4002", 2000, 10)).unwrap();
    let p_id = p["id"].as_str().unwrap();

    // Cajero sin permiso de cambiar precio intenta vender a $15.00 en vez de $20.00
    let err_perm = create_sale(
        &cashier,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(p_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 1500,
                discount_cents: None,
                price_override_reason: Some("Descuento especial".to_string()),
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 1500,
            payments: None,
            customer_id: None,
            note: String::new(),
            discount_cents: 0,
        },
    )
    .unwrap_err();
    assert!(err_perm.to_string().contains("cambiar_precio"));

    // Dueño intenta cambiar precio sin motivo
    let err_reason = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(p_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 1500,
                discount_cents: None,
                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 1500,
            payments: None,
            customer_id: None,
            note: String::new(),
            discount_cents: 0,
        },
    )
    .unwrap_err();
    assert!(err_reason
        .to_string()
        .contains("motivo del cambio de precio"));

    // Dueño con motivo válido
    let res = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(p_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 1500,
                discount_cents: None,
                price_override_reason: Some("Promoción mostrador".to_string()),
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 1500,
            payments: None,
            customer_id: None,
            note: String::new(),
            discount_cents: 0,
        },
    )
    .unwrap();
    let sale_id = res["id"].as_str().unwrap();

    let detail = get_sale(&store.conn, sale_id).unwrap().unwrap();
    let item = &detail["items"][0];
    assert_eq!(item["unit_price_cents"], 1500);

    let list_price: i64 = store
        .conn
        .query_row(
            "SELECT list_price_cents FROM sale_items WHERE sale_id = ?1",
            rusqlite::params![sale_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(list_price, 2000);
}

// R21: Descuento que deja línea en cero o menos es rechazado
#[test]
fn venta_descuento_global_no_puede_dejar_linea_en_cero() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(&owner, &mut store, sample_prod("Caramelo", "4003", 50, 10)).unwrap();
    let p_id = p["id"].as_str().unwrap();

    // Descuento igual al total del producto (50 centavos de descuento en carrito de 50 centavos)
    let err = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(p_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 50,
                discount_cents: None,
                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 50,
            payments: None,
            customer_id: None,
            note: String::new(),
            discount_cents: 50,
        },
    )
    .unwrap_err();
    assert!(
        err.to_string().contains("superar el total") || err.to_string().contains("cero o menos")
    );
}

// R23: Pagos con monto <= 0 son rechazados
#[test]
fn venta_rechaza_pago_con_monto_menor_o_igual_a_cero() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(&owner, &mut store, sample_prod("Agua", "4004", 1000, 10)).unwrap();
    let p_id = p["id"].as_str().unwrap();

    let err = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(p_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 1000,
                discount_cents: None,
                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 1000,
            payments: Some(vec![
                PaymentPartInput {
                    method: PAYMENT_CASH.to_string(),
                    amount_cents: 1000,
                    reference: None,
                },
                PaymentPartInput {
                    method: PAYMENT_CARD.to_string(),
                    amount_cents: 0, // Invalido R23
                    reference: None,
                },
            ]),
            customer_id: None,
            note: String::new(),
            discount_cents: 0,
        },
    )
    .unwrap_err();
    assert!(err.to_string().contains("mayor que cero"));
}

// R26, B13: Asignacion de folio consecutivo de 5 digitos desde meta.sale_seq
#[test]
fn venta_asigna_folio_consecutivo_de_5_digitos() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(&owner, &mut store, sample_prod("Jugo", "4005", 1500, 10)).unwrap();
    let p_id = p["id"].as_str().unwrap();

    let s1 = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(p_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 1500,
                discount_cents: None,
                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 1500,
            payments: None,
            customer_id: None,
            note: String::new(),
            discount_cents: 0,
        },
    )
    .unwrap();
    let folio1 = s1["folio"].as_str().unwrap();
    assert!(
        folio1.ends_with("-00001"),
        "Folio debe terminar en -00001: {folio1}"
    );

    let s2 = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(p_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 1500,
                discount_cents: None,
                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 1500,
            payments: None,
            customer_id: None,
            note: String::new(),
            discount_cents: 0,
        },
    )
    .unwrap();
    let folio2 = s2["folio"].as_str().unwrap();
    assert!(
        folio2.ends_with("-00002"),
        "Folio debe terminar en -00002: {folio2}"
    );
}

#[test]
fn pagos_invalidos_explican_el_motivo_y_sin_pagos_se_usa_la_forma_de_pago() {
    // R23: cada pago > 0; el efectivo debe alcanzar; la forma de pago debe existir.
    let mut store = Store::open_memory("Tienda").unwrap();
    let cashier = cashier_actor();
    let p = upsert_product(
        &owner_actor(),
        &mut store,
        sample_prod("Playera", "1001", 15000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap().to_string();

    let mut vender = |metodo: &str, recibido: i64, pagos: Option<Vec<PaymentPartInput>>| {
        create_sale(
            &cashier,
            &mut store,
            SaleInput {
                items: vec![SaleItemInput {
                    product_id: Some(prod_id.clone()),
                    code: None,
                    name: None,
                    qty_milli: 1000,
                    unit_price_cents: 15000,
                    discount_cents: None,
                    price_override_reason: None,
                }],
                payment_method: metodo.to_string(),
                paid_cents: recibido,
                payments: pagos,
                customer_id: None,
                note: String::new(),
                discount_cents: 0,
            },
        )
    };
    let pago = |metodo: &str, centavos: i64| PaymentPartInput {
        method: metodo.to_string(),
        amount_cents: centavos,
        reference: None,
    };

    let sin_alcanzar = vender(PAYMENT_CASH, 10_000, None).unwrap_err().to_string();
    assert!(
        sin_alcanzar.contains("el efectivo recibido no alcanza"),
        "{sin_alcanzar}"
    );
    let desconocida = vender("cripto", 0, Some(vec![pago("cripto", 15_000)]))
        .unwrap_err()
        .to_string();
    assert!(
        desconocida.contains("Forma de pago desconocida: cripto"),
        "{desconocida}"
    );
    let en_cero = vender(PAYMENT_CASH, 0, Some(vec![pago(PAYMENT_CASH, 0)]))
        .unwrap_err()
        .to_string();
    assert!(en_cero.contains("mayor que cero"), "{en_cero}");

    // Sin lista de pagos: efectivo usa lo recibido (y da cambio); tarjeta usa el total.
    let efectivo = vender(PAYMENT_CASH, 20_000, None).unwrap();
    assert_eq!(efectivo["change_cents"], 5_000);
    let tarjeta = vender(PAYMENT_CARD, 0, None).unwrap();
    assert_eq!(tarjeta["paid_cents"], 15_000);
    assert_eq!(tarjeta["change_cents"], 0);
}
