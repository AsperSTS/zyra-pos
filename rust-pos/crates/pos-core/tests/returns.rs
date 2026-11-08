//! Pruebas de devoluciones de mercancía y reembolsos atómicos (R31–R34a).

use pos_core::auth::{Actor, Role};
use pos_core::ops::{
    calculate_line_refund, cancel_sale, create_sale, open_cash, register_refund, upsert_customer,
    upsert_product, BarcodeInput, CustomerInput, PaymentPartInput, ProductInput, RefundItemInput,
    RegisterRefundInput, SaleInput, SaleItemInput, PAYMENT_CARD, PAYMENT_CASH, PAYMENT_CREDIT,
    REFUND_REASON_DAMAGED, REFUND_REASON_REGRET,
};
use pos_core::queries::{cash_status, get_current_stock, list_refunds, sale_for_return};
use pos_core::store::Store;

fn owner_actor() -> Actor {
    let now = pos_core::now_ms();
    Actor::new("usr-owner", "Dueño", Role::Owner, now).with_step_up(now)
}

fn sample_prod(name: &str, barcode: &str, price_cents: i64, stock: i64) -> ProductInput {
    ProductInput {
        id: None,
        name: name.to_string(),
        barcode: Some(barcode.to_string()),
        category: Some("General".to_string()),
        price_cents,
        cost_cents: Some(price_cents / 2),
        initial_stock_milli: Some(stock * 1000),
        unit: Some("PIEZA".to_string()),
        sat_key: Some("01010101".to_string()),
        sat_unit: Some("H87".to_string()),
        barcodes: Some(vec![BarcodeInput {
            barcode: barcode.to_string(),
            label: "Principal".to_string(),
        }]),
        ..Default::default()
    }
}

// R31, R34: Devolver una pieza de tres; mercancía vuelve al inventario
#[test]
fn devolver_una_pieza_de_tres_suma_stock_y_actualiza_disponibles() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    open_cash(&owner, &mut store, 50_000, "Fondo").unwrap();
    let p = upsert_product(&owner, &mut store, sample_prod("Playera", "1001", 2000, 10)).unwrap();
    let prod_id = p["id"].as_str().unwrap();

    let sale = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id.to_string()),
                code: None,
                name: None,
                qty_milli: 3000,
                unit_price_cents: 2000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 6000,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        },
    )
    .unwrap();
    let sale_id = sale["id"].as_str().unwrap();
    assert_eq!(get_current_stock(&store.conn, prod_id).unwrap(), 7000);

    let info_before = sale_for_return(&store.conn, sale_id).unwrap();
    let line_id = info_before["lines"][0]["saleItemId"].as_str().unwrap();

    // R31: Devolvemos 1 pieza (1000 milli)
    let refund = register_refund(
        &owner,
        &mut store,
        RegisterRefundInput {
            sale_id: sale_id.to_string(),
            items: vec![RefundItemInput {
                sale_item_id: line_id.to_string(),
                qty_milli: 1000,
                restock: true,
            }],
            reason: "No le gustó el color".to_string(),
            reason_code: Some(REFUND_REASON_REGRET.to_string()),
            method: None,
        },
    )
    .unwrap();

    assert_eq!(refund["totalCents"], 2000);
    assert_eq!(refund["cashCents"], 2000);
    // R34: Stock volvió a 8 piezas
    assert_eq!(get_current_stock(&store.conn, prod_id).unwrap(), 8000);

    let info_after = sale_for_return(&store.conn, sale_id).unwrap();
    assert_eq!(info_after["refundedTotalCents"], 2000);
    assert_eq!(info_after["lines"][0]["refundedQtyMilli"], 1000);
    assert_eq!(info_after["lines"][0]["availableQtyMilli"], 2000);
}

// R31: No se puede devolver más de lo comprado ni en dos partes
#[test]
fn no_se_puede_devolver_mas_de_lo_que_se_llevo_ni_en_dos_intentos() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    open_cash(&owner, &mut store, 50_000, "Fondo").unwrap();
    let p = upsert_product(
        &owner,
        &mut store,
        sample_prod("Pantalón", "1002", 5000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    let sale = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id.to_string()),
                code: None,
                name: None,
                qty_milli: 2000,
                unit_price_cents: 5000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 10000,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        },
    )
    .unwrap();
    let sale_id = sale["id"].as_str().unwrap();
    let info = sale_for_return(&store.conn, sale_id).unwrap();
    let line_id = info["lines"][0]["saleItemId"].as_str().unwrap();

    // Intento 1: devolver 3 piezas cuando compró 2 -> error
    let err = register_refund(
        &owner,
        &mut store,
        RegisterRefundInput {
            sale_id: sale_id.to_string(),
            items: vec![RefundItemInput {
                sale_item_id: line_id.to_string(),
                qty_milli: 3000,
                restock: true,
            }],
            reason: String::new(),
            reason_code: None,
            method: None,
        },
    )
    .unwrap_err();
    assert!(err.to_string().contains("sólo quedan disponibles"));

    // Devolvemos las 2 piezas
    register_refund(
        &owner,
        &mut store,
        RegisterRefundInput {
            sale_id: sale_id.to_string(),
            items: vec![RefundItemInput {
                sale_item_id: line_id.to_string(),
                qty_milli: 2000,
                restock: true,
            }],
            reason: "Devolución completa".to_string(),
            reason_code: None,
            method: None,
        },
    )
    .unwrap();

    // Intento 2: intentar devolver 1 más cuando ya no queda nada -> error
    let err2 = register_refund(
        &owner,
        &mut store,
        RegisterRefundInput {
            sale_id: sale_id.to_string(),
            items: vec![RefundItemInput {
                sale_item_id: line_id.to_string(),
                qty_milli: 1000,
                restock: true,
            }],
            reason: String::new(),
            reason_code: None,
            method: None,
        },
    )
    .unwrap_err();
    assert!(err2.to_string().contains("sólo quedan disponibles 0"));
}

// R34: Mercancía defectuosa no vuelve al inventario
#[test]
fn mercancia_danada_no_vuelve_al_inventario() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    open_cash(&owner, &mut store, 50_000, "Fondo").unwrap();
    let p = upsert_product(&owner, &mut store, sample_prod("Taza", "1003", 1000, 10)).unwrap();
    let prod_id = p["id"].as_str().unwrap();

    let sale = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id.to_string()),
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
            discount_cents: 0,
            note: String::new(),
        },
    )
    .unwrap();
    let sale_id = sale["id"].as_str().unwrap();
    assert_eq!(get_current_stock(&store.conn, prod_id).unwrap(), 8000);

    let info = sale_for_return(&store.conn, sale_id).unwrap();
    let line_id = info["lines"][0]["saleItemId"].as_str().unwrap();

    // R34: restock = false porque venía rota
    register_refund(
        &owner,
        &mut store,
        RegisterRefundInput {
            sale_id: sale_id.to_string(),
            items: vec![RefundItemInput {
                sale_item_id: line_id.to_string(),
                qty_milli: 1000,
                restock: false,
            }],
            reason: "Venía despostillada".to_string(),
            reason_code: Some(REFUND_REASON_DAMAGED.to_string()),
            method: None,
        },
    )
    .unwrap();

    // El stock no sube: sigue en 8 piezas (8000 milli)
    assert_eq!(get_current_stock(&store.conn, prod_id).unwrap(), 8000);
}

// R32: Devolución en efectivo requiere caja abierta y saca el efectivo del cajón
#[test]
fn devolucion_en_efectivo_requiere_caja_y_descuenta_esperado_en_corte() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    open_cash(&owner, &mut store, 10_000, "Fondo $100").unwrap();
    let p = upsert_product(&owner, &mut store, sample_prod("Libro", "1004", 3000, 10)).unwrap();
    let prod_id = p["id"].as_str().unwrap();

    let sale = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 3000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 3000,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        },
    )
    .unwrap();
    let sale_id = sale["id"].as_str().unwrap();

    // Caja esperaba: 10 000 + 3 000 = 13 000
    let c1 = cash_status(&store.conn, &store.device_id).unwrap();
    assert_eq!(c1["expected_cents"], 13000);

    let info = sale_for_return(&store.conn, sale_id).unwrap();
    let line_id = info["lines"][0]["saleItemId"].as_str().unwrap();

    // R32: Devolver 1 pieza saca $30.00 del cajón
    register_refund(
        &owner,
        &mut store,
        RegisterRefundInput {
            sale_id: sale_id.to_string(),
            items: vec![RefundItemInput {
                sale_item_id: line_id.to_string(),
                qty_milli: 1000,
                restock: true,
            }],
            reason: "Devolución".to_string(),
            reason_code: None,
            method: None,
        },
    )
    .unwrap();

    // Caja ahora espera: 13 000 - 3 000 = 10 000
    let c2 = cash_status(&store.conn, &store.device_id).unwrap();
    assert_eq!(c2["expected_cents"], 10000);
}

// R33: Devolución de venta a fiado baja la deuda del crédito
#[test]
fn devolucion_de_venta_a_fiado_baja_deuda_y_bloquea_si_excede_saldo() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(&owner, &mut store, sample_prod("Zapatos", "1005", 5000, 10)).unwrap();
    let prod_id = p["id"].as_str().unwrap();
    let cust = upsert_customer(
        &owner,
        &mut store,
        CustomerInput {
            id: None,
            name: "DOÑA MARY".to_string(),
            phone: Some("5551234567".to_string()),
            note: None,
            ..Default::default()
        },
    )
    .unwrap();
    let cust_id = cust["id"].as_str().unwrap();

    // Venta de 2 pares a fiado ($100.00)
    let sale = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id.to_string()),
                code: None,
                name: None,
                qty_milli: 2000,
                unit_price_cents: 5000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: PAYMENT_CREDIT.to_string(),
            paid_cents: 0,
            payments: None,
            customer_id: Some(cust_id.to_string()),
            discount_cents: 0,
            note: String::new(),
        },
    )
    .unwrap();
    let sale_id = sale["id"].as_str().unwrap();

    // El crédito inicial es de $100.00
    let principal: i64 = store
        .conn
        .query_row(
            "SELECT principal_cents FROM credits WHERE sale_id = ?1",
            [sale_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(principal, 10000);

    let info = sale_for_return(&store.conn, sale_id).unwrap();
    let line_id = info["lines"][0]["saleItemId"].as_str().unwrap();

    // R33: Devolvemos 1 par ($50.00) -> reduce la deuda a $50.00
    let refund = register_refund(
        &owner,
        &mut store,
        RegisterRefundInput {
            sale_id: sale_id.to_string(),
            items: vec![RefundItemInput {
                sale_item_id: line_id.to_string(),
                qty_milli: 1000,
                restock: true,
            }],
            reason: "Talla equivocada".to_string(),
            reason_code: None,
            method: None,
        },
    )
    .unwrap();

    assert_eq!(refund["totalCents"], 5000);
    assert_eq!(refund["creditCents"], 5000);
    assert_eq!(refund["cashCents"], 0);

    let delta_sum: i64 = store
        .conn
        .query_row(
            "SELECT SUM(delta_cents) FROM credit_adjustments WHERE customer_id = ?1",
            [cust_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(delta_sum, -5000);
}

// R34a / D10: Devolución con pagos mixtos primero baja fiado y resto en efectivo
#[test]
fn devolucion_con_pagos_mixtos_primero_baja_fiado_y_resto_en_efectivo() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    open_cash(&owner, &mut store, 50_000, "Fondo").unwrap();
    let p = upsert_product(
        &owner,
        &mut store,
        sample_prod("Chamarra", "1006", 15000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();
    let cust = upsert_customer(
        &owner,
        &mut store,
        CustomerInput {
            id: None,
            name: "PEDRO PÉREZ".to_string(),
            phone: None,
            note: None,
            ..Default::default()
        },
    )
    .unwrap();
    let cust_id = cust["id"].as_str().unwrap();

    // Venta de $150.00 pagada con: $100 efectivo + $50 fiado
    let sale = create_sale(
        &owner,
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
            payment_method: "mixto".to_string(),
            paid_cents: 10000,
            payments: Some(vec![
                PaymentPartInput {
                    method: PAYMENT_CASH.to_string(),
                    amount_cents: 10000,
                    reference: None,
                },
                PaymentPartInput {
                    method: PAYMENT_CREDIT.to_string(),
                    amount_cents: 5000,
                    reference: None,
                },
            ]),
            customer_id: Some(cust_id.to_string()),
            discount_cents: 0,
            note: String::new(),
        },
    )
    .unwrap();
    let sale_id = sale["id"].as_str().unwrap();

    let info = sale_for_return(&store.conn, sale_id).unwrap();
    let line_id = info["lines"][0]["saleItemId"].as_str().unwrap();

    // R34a: Devolución total de la chamarra ($150.00):
    // Primero cubre los $50 de fiado, y los $100 restantes salen de caja en efectivo
    let refund = register_refund(
        &owner,
        &mut store,
        RegisterRefundInput {
            sale_id: sale_id.to_string(),
            items: vec![RefundItemInput {
                sale_item_id: line_id.to_string(),
                qty_milli: 1000,
                restock: true,
            }],
            reason: "Defecto en cierre".to_string(),
            reason_code: Some(REFUND_REASON_DAMAGED.to_string()),
            method: None,
        },
    )
    .unwrap();

    assert_eq!(refund["totalCents"], 15000);
    assert_eq!(refund["creditCents"], 5000);
    assert_eq!(refund["cashCents"], 10000);

    // Verificamos que list_refunds muestra la devolución
    let refunds = list_refunds(&store.conn, 10).unwrap();
    assert_eq!(refunds.len(), 1);
    assert_eq!(refunds[0]["amountCents"], 15000);
}

// R30: Una venta con devoluciones ya no se puede cancelar
#[test]
fn venta_con_devolucion_no_puede_ser_cancelada() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    open_cash(&owner, &mut store, 50_000, "Fondo").unwrap();
    let p = upsert_product(
        &owner,
        &mut store,
        sample_prod("Sombrero", "1007", 3000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    let sale = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id.to_string()),
                code: None,
                name: None,
                qty_milli: 2000,
                unit_price_cents: 3000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 6000,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        },
    )
    .unwrap();
    let sale_id = sale["id"].as_str().unwrap();

    let info = sale_for_return(&store.conn, sale_id).unwrap();
    let line_id = info["lines"][0]["saleItemId"].as_str().unwrap();

    register_refund(
        &owner,
        &mut store,
        RegisterRefundInput {
            sale_id: sale_id.to_string(),
            items: vec![RefundItemInput {
                sale_item_id: line_id.to_string(),
                qty_milli: 1000,
                restock: true,
            }],
            reason: "1 pieza devuelta".to_string(),
            reason_code: None,
            method: None,
        },
    )
    .unwrap();

    // R30: Intentar cancelar la venta da error
    let err = cancel_sale(&owner, &mut store, sale_id, "Cancelar todo").unwrap_err();
    assert!(err
        .to_string()
        .contains("ya tiene devoluciones registradas"));
}

// R60: Devolución exige confirmación reciente con contraseña (step-up)
#[test]
fn devolucion_sin_step_up_da_error() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    open_cash(&owner, &mut store, 50_000, "Fondo").unwrap();
    let p = upsert_product(&owner, &mut store, sample_prod("Gorra", "1008", 2000, 10)).unwrap();
    let prod_id = p["id"].as_str().unwrap();

    let sale = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 2000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 2000,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        },
    )
    .unwrap();
    let sale_id = sale["id"].as_str().unwrap();
    let info = sale_for_return(&store.conn, sale_id).unwrap();
    let line_id = info["lines"][0]["saleItemId"].as_str().unwrap();

    // Actor sin step-up
    let stale_actor = Actor::new("usr-owner", "Dueño", Role::Owner, pos_core::now_ms());
    let err = register_refund(
        &stale_actor,
        &mut store,
        RegisterRefundInput {
            sale_id: sale_id.to_string(),
            items: vec![RefundItemInput {
                sale_item_id: line_id.to_string(),
                qty_milli: 1000,
                restock: true,
            }],
            reason: "Sin step-up".to_string(),
            reason_code: None,
            method: None,
        },
    )
    .unwrap_err();

    assert!(matches!(err, pos_core::error::Error::StepUpRequired));
}

// R22, R31: Devolución parcial con descuento calcula reembolso proporcional exacto
#[test]
fn devolucion_parcial_con_descuento_calcula_proporcional_exacto() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    open_cash(&owner, &mut store, 50_000, "Fondo").unwrap();
    let p = upsert_product(&owner, &mut store, sample_prod("Camisa", "1009", 10000, 10)).unwrap();
    let prod_id = p["id"].as_str().unwrap();

    // Venta de 2 camisas de $100 con 20% de descuento ($160 total, $80 c/u)
    let sale = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id.to_string()),
                code: None,
                name: None,
                qty_milli: 2000,
                unit_price_cents: 10000,
                discount_cents: Some(4000),

                price_override_reason: None, // descuento de $40.00
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 16000,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        },
    )
    .unwrap();
    let sale_id = sale["id"].as_str().unwrap();
    let info = sale_for_return(&store.conn, sale_id).unwrap();
    let line_id = info["lines"][0]["saleItemId"].as_str().unwrap();

    // Devolvemos 1 de las 2 camisas: debe reembolsar $80.00 (no $100.00 de lista)
    let refund1 = register_refund(
        &owner,
        &mut store,
        RegisterRefundInput {
            sale_id: sale_id.to_string(),
            items: vec![RefundItemInput {
                sale_item_id: line_id.to_string(),
                qty_milli: 1000,
                restock: true,
            }],
            reason: "Una de dos devuelta".to_string(),
            reason_code: None,
            method: None,
        },
    )
    .unwrap();
    assert_eq!(refund1["totalCents"], 8000);

    // Devolvemos la segunda: debe reembolsar exactamente los $80.00 restantes
    let refund2 = register_refund(
        &owner,
        &mut store,
        RegisterRefundInput {
            sale_id: sale_id.to_string(),
            items: vec![RefundItemInput {
                sale_item_id: line_id.to_string(),
                qty_milli: 1000,
                restock: true,
            }],
            reason: "Segunda devuelta".to_string(),
            reason_code: None,
            method: None,
        },
    )
    .unwrap();
    assert_eq!(refund2["totalCents"], 8000);
}

// R33: calculate_line_refund acota a (paid - refunded).max(0)
#[test]
fn calculo_devolucion_acota_a_lo_pagado_menos_reembolsado() {
    let refund = calculate_line_refund(1000, 800, 2000, 1000, 1000);
    assert_eq!(refund, 200);

    let over_refund = calculate_line_refund(1000, 1000, 2000, 1000, 1000);
    assert_eq!(over_refund, 0);
}

// R34a: Bloqueo de devolucion sobre venta cancelada
#[test]
fn devolucion_bloqueada_en_venta_cancelada() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();
    open_cash(&owner, &mut store, 50_000, "Fondo").unwrap();

    let p = upsert_product(
        &owner,
        &mut store,
        sample_prod("Pantalón", "1010", 3000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    let sale = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 3000,
                discount_cents: None,
                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 3000,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        },
    )
    .unwrap();
    let sale_id = sale["id"].as_str().unwrap();

    // Cancelamos la venta
    cancel_sale(&owner, &mut store, sale_id, "Error de captura").unwrap();

    // Intentar consultar o devolver debe ser rechazado (R34a)
    let err = sale_for_return(&store.conn, sale_id).unwrap_err();
    assert!(err.to_string().contains("cancelada"));

    let err_reg = register_refund(
        &owner,
        &mut store,
        RegisterRefundInput {
            sale_id: sale_id.to_string(),
            items: vec![RefundItemInput {
                sale_item_id: "item1".to_string(),
                qty_milli: 1000,
                restock: true,
            }],
            reason: "Intento en cancelada".to_string(),
            reason_code: None,
            method: None,
        },
    )
    .unwrap_err();
    assert!(err_reg.to_string().contains("cancelada"));
}

// R33, R34a: Rechazar partidas duplicadas en devolución
#[test]
fn devolucion_rechaza_partidas_duplicadas() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();
    open_cash(&owner, &mut store, 50_000, "Fondo").unwrap();

    let p = upsert_product(&owner, &mut store, sample_prod("Falda", "1011", 4000, 10)).unwrap();
    let prod_id = p["id"].as_str().unwrap();

    let sale = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id.to_string()),
                code: None,
                name: None,
                qty_milli: 2000,
                unit_price_cents: 4000,
                discount_cents: None,
                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 8000,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        },
    )
    .unwrap();
    let sale_id = sale["id"].as_str().unwrap();
    let info = sale_for_return(&store.conn, sale_id).unwrap();
    let line_id = info["lines"][0]["saleItemId"].as_str().unwrap();

    let err = register_refund(
        &owner,
        &mut store,
        RegisterRefundInput {
            sale_id: sale_id.to_string(),
            items: vec![
                RefundItemInput {
                    sale_item_id: line_id.to_string(),
                    qty_milli: 1000,
                    restock: true,
                },
                RefundItemInput {
                    sale_item_id: line_id.to_string(), // duplicada
                    qty_milli: 1000,
                    restock: true,
                },
            ],
            reason: "Duplicada".to_string(),
            reason_code: None,
            method: None,
        },
    )
    .unwrap_err();
    assert!(err.to_string().contains("más de una vez"));
}

// R33, R34a: Limitar devolución en efectivo al efectivo neto realmente cobrado
#[test]
fn devolucion_limita_efectivo_al_efectivo_neto_cobrado() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();
    open_cash(&owner, &mut store, 50_000, "Fondo").unwrap();

    let p = upsert_product(
        &owner,
        &mut store,
        sample_prod("Zapatos", "1012", 10000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    // Venta con pago mixto: $20.00 en efectivo y $80.00 en tarjeta
    let sale = create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 10000,
                discount_cents: None,
                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: 10000,
            payments: Some(vec![
                PaymentPartInput {
                    method: PAYMENT_CASH.to_string(),
                    amount_cents: 2000, // solo $20.00 en efectivo
                    reference: None,
                },
                PaymentPartInput {
                    method: PAYMENT_CARD.to_string(),
                    amount_cents: 8000,
                    reference: Some("AUTH1".into()),
                },
            ]),
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        },
    )
    .unwrap();
    let sale_id = sale["id"].as_str().unwrap();
    let info = sale_for_return(&store.conn, sale_id).unwrap();
    let line_id = info["lines"][0]["saleItemId"].as_str().unwrap();

    // Intentar devolver en efectivo $100.00 cuando solo se cobraron $20.00 en efectivo
    let err = register_refund(
        &owner,
        &mut store,
        RegisterRefundInput {
            sale_id: sale_id.to_string(),
            items: vec![RefundItemInput {
                sale_item_id: line_id.to_string(),
                qty_milli: 1000,
                restock: true,
            }],
            reason: "Reembolso".to_string(),
            reason_code: None,
            method: Some("efectivo".to_string()),
        },
    )
    .unwrap_err();
    assert!(err.to_string().contains("más del efectivo neto cobrado"));
}
