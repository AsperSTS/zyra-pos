//! Pruebas del módulo.

use super::*;
use crate::money::{Cents, Milli};
use payloads::*;

#[test]
fn serializacion_event_kind_conocido_y_desconocido() {
    let kind = EventKind::SaleCompleted;
    let json = serde_json::to_string(&kind).unwrap();
    assert_eq!(json, "\"sale.completed\"");
    let de: EventKind = serde_json::from_str(&json).unwrap();
    assert_eq!(de, EventKind::SaleCompleted);

    let unknown_json = "\"custom.future_event\"";
    let de_unknown: EventKind = serde_json::from_str(unknown_json).unwrap();
    assert_eq!(
        de_unknown,
        EventKind::Unknown("custom.future_event".to_string())
    );
    assert_eq!(de_unknown.as_str(), "custom.future_event");
}

#[test]
fn ida_y_vuelta_json_usuarios_y_sesion() {
    let p1 = UserCreatedPayload {
        user_id: "usr_1".into(),
        name: "Asper".into(),
        username: "admin".into(),
        role: "admin".into(),
        pin_hash: "hash_123".into(),
        active: true,
        created_at: 1700000000000,
    };
    let s1 = serde_json::to_string(&p1).unwrap();
    let d1: UserCreatedPayload = serde_json::from_str(&s1).unwrap();
    assert_eq!(p1, d1);

    let p2 = UserUpdatedPayload {
        user_id: "usr_1".into(),
        name: Some("Nuevo".into()),
        username: None,
        role: Some("cashier".into()),
        active: Some(false),
    };
    let s2 = serde_json::to_string(&p2).unwrap();
    let d2: UserUpdatedPayload = serde_json::from_str(&s2).unwrap();
    assert_eq!(p2, d2);

    let p3 = UserPinChangedPayload {
        user_id: "usr_1".into(),
        pin_hash: "hash_456".into(),
    };
    let s3 = serde_json::to_string(&p3).unwrap();
    let d3: UserPinChangedPayload = serde_json::from_str(&s3).unwrap();
    assert_eq!(p3, d3);

    let p4 = UserDeactivatedPayload {
        user_id: "usr_1".into(),
        reason: Some("baja".into()),
    };
    let s4 = serde_json::to_string(&p4).unwrap();
    let d4: UserDeactivatedPayload = serde_json::from_str(&s4).unwrap();
    assert_eq!(p4, d4);

    let p5 = AuthSessionStartedPayload {
        session_id: "ses_1".into(),
        user_id: "usr_1".into(),
        device_id: "dev_1".into(),
        started_at: 1700000000000,
        method: "pin".into(),
    };
    let s5 = serde_json::to_string(&p5).unwrap();
    let d5: AuthSessionStartedPayload = serde_json::from_str(&s5).unwrap();
    assert_eq!(p5, d5);
}

#[test]
fn ida_y_vuelta_json_dispositivos() {
    let p1 = DeviceRevokedPayload {
        revoked_at: 1700000000000,
        device_id: "dev_9".into(),
        revoked_by: "usr_1".into(),
        reason: "extravío".into(),
    };
    let s1 = serde_json::to_string(&p1).unwrap();
    let d1: DeviceRevokedPayload = serde_json::from_str(&s1).unwrap();
    assert_eq!(p1, d1);

    let p2 = DeviceQuarantineResolvedPayload {
        quarantine_id: "q_1".into(),
        action: "admitted".into(),
        resolution_note: Some("revisado".into()),
    };
    let s2 = serde_json::to_string(&p2).unwrap();
    let d2: DeviceQuarantineResolvedPayload = serde_json::from_str(&s2).unwrap();
    assert_eq!(p2, d2);
}

#[test]
fn ida_y_vuelta_json_catalogo() {
    let p1 = ProductCreatedPayload {
        product_id: "prod_1".into(),
        barcode: "75010001".into(),
        internal_code: Some("INT01".into()),
        name: "Cuaderno Profesional".into(),
        search_name: "CUADERNO PROFESIONAL".into(),
        category: "Papelería".into(),
        unit: "PIEZA".into(),
        price_cents: Cents(2500),
        cost_cents: Some(Cents(1800)),
        stock_min_milli: Some(Milli(5000)),
        active: true,
        sat_key: Some("44122000".into()),
        sat_unit: Some("H87".into()),
    };
    let s1 = serde_json::to_string(&p1).unwrap();
    let d1: ProductCreatedPayload = serde_json::from_str(&s1).unwrap();
    assert_eq!(p1, d1);

    let p2 = ProductUpdatedPayload {
        product_id: "prod_1".into(),
        fields: ProductUpdatedFields {
            price_cents: Some(Cents(2700)),
            ..Default::default()
        },
    };
    let s2 = serde_json::to_string(&p2).unwrap();
    let d2: ProductUpdatedPayload = serde_json::from_str(&s2).unwrap();
    assert_eq!(p2, d2);

    let p3 = ProductBarcodeAddedPayload {
        product_id: "prod_1".into(),
        barcode: "75010002".into(),
        label: Some("Paquete".into()),
    };
    let s3 = serde_json::to_string(&p3).unwrap();
    let d3: ProductBarcodeAddedPayload = serde_json::from_str(&s3).unwrap();
    assert_eq!(p3, d3);

    let p4 = ProductBarcodeRemovedPayload {
        product_id: "prod_1".into(),
        barcode: "75010002".into(),
    };
    let s4 = serde_json::to_string(&p4).unwrap();
    let d4: ProductBarcodeRemovedPayload = serde_json::from_str(&s4).unwrap();
    assert_eq!(p4, d4);

    let p5 = CategoryCreatedPayload {
        category_id: "cat_1".into(),
        name: "Papelería".into(),
        parent_id: None,
    };
    let s5 = serde_json::to_string(&p5).unwrap();
    let d5: CategoryCreatedPayload = serde_json::from_str(&s5).unwrap();
    assert_eq!(p5, d5);

    let p6 = UnitCreatedPayload {
        unit_id: "u_pza".into(),
        name: "Pieza".into(),
        symbol: "pza".into(),
        allow_fractional: false,
    };
    let s6 = serde_json::to_string(&p6).unwrap();
    let d6: UnitCreatedPayload = serde_json::from_str(&s6).unwrap();
    assert_eq!(p6, d6);

    let p7 = CodeConflictResolvedPayload {
        conflict_id: "c_1".into(),
        barcode: "75010001".into(),
        chosen_product_id: "prod_1".into(),
        resolved_by: "usr_1".into(),
        reassigned_code: Some("75010001_ALT".into()),
    };
    let s7 = serde_json::to_string(&p7).unwrap();
    let d7: CodeConflictResolvedPayload = serde_json::from_str(&s7).unwrap();
    assert_eq!(p7, d7);

    let p8 = ProductUpsertPayload {
        product: ProductUpsertProductPayload {
            id: "p_1".into(),
            barcode: "75010001".into(),
            internal_code: Some("INT01".into()),
            name: "PAN".into(),
            search_name: "pan".into(),
            category: "ABARROTES".into(),
            price_cents: Cents(1500),
            cost_cents: Some(Cents(1000)),
            unit: "PIEZA".into(),
            stock_min_milli: Milli(5000),
            active: true,
            sat_key: None,
            sat_unit: None,
        },
        barcodes: vec![ProductBarcodeItemPayload {
            barcode: "75010002".into(),
            label: Some("Paquete".into()),
        }],
    };
    let s8 = serde_json::to_string(&p8).unwrap();
    let d8: ProductUpsertPayload = serde_json::from_str(&s8).unwrap();
    assert_eq!(p8, d8);
}

#[test]
fn ida_y_vuelta_json_precios() {
    let p1 = PriceChangedPayload {
        product_id: "prod_1".into(),
        price_cents: Cents(3000),
        old_price_cents: Cents(2500),
        strategy: "ALL".into(),
        reason: Some("Aumento de proveedor".into()),
    };
    let s1 = serde_json::to_string(&p1).unwrap();
    let d1: PriceChangedPayload = serde_json::from_str(&s1).unwrap();
    assert_eq!(p1, d1);

    let p2 = PriceScheduledPayload {
        schedule_id: "sch_1".into(),
        product_id: "prod_1".into(),
        scheduled_price_cents: Cents(3200),
        effective_at: 1750000000000,
        threshold_stock_milli: Milli(0),
        apply_mode: "NEW_ONLY".into(),
        reason: None,
    };
    let s2 = serde_json::to_string(&p2).unwrap();
    let d2: PriceScheduledPayload = serde_json::from_str(&s2).unwrap();
    assert_eq!(p2, d2);

    let p3 = PriceScheduleCancelledPayload {
        product_id: "prod_1".into(),
        schedule_id: Some("sch_1".into()),
        reason: Some("Cancelado por gerencia".into()),
    };
    let s3 = serde_json::to_string(&p3).unwrap();
    let d3: PriceScheduleCancelledPayload = serde_json::from_str(&s3).unwrap();
    assert_eq!(p3, d3);
}

#[test]
fn ida_y_vuelta_json_stock() {
    let p1 = StockReceivedPayload {
        move_id: Some("m_1".into()),
        product_id: "p_1".into(),
        qty_milli: Milli(10000),
        unit_cost_cents: Some(Cents(1500)),
        supplier: Some("Distribuidora".into()),
        reference: Some("FAC-123".into()),
        note: None,
        reason: "compra".into(),
    };
    let s1 = serde_json::to_string(&p1).unwrap();
    let d1: StockReceivedPayload = serde_json::from_str(&s1).unwrap();
    assert_eq!(p1, d1);

    let p2 = StockAdjustedPayload {
        move_id: "m_2".into(),
        product_id: "p_1".into(),
        delta_milli: Milli(-2000),
        reason: "Ajuste físico".into(),
        note: Some("conteo rápido".into()),
    };
    let s2 = serde_json::to_string(&p2).unwrap();
    let d2: StockAdjustedPayload = serde_json::from_str(&s2).unwrap();
    assert_eq!(p2, d2);

    let p3 = StockCountedPayload {
        move_id: "m_3".into(),
        product_id: "p_1".into(),
        counted_milli: Milli(8000),
        previous_milli: Milli(10000),
        reason: "conteo_fisico".into(),
        note: String::new(),
    };
    let s3 = serde_json::to_string(&p3).unwrap();
    let d3: StockCountedPayload = serde_json::from_str(&s3).unwrap();
    assert_eq!(p3, d3);

    let p4 = StockLossPayload {
        move_id: "m_4".into(),
        product_id: "p_1".into(),
        qty_milli: Milli(1000),
        reason: "Dañado".into(),
        note: None,
    };
    let s4 = serde_json::to_string(&p4).unwrap();
    let d4: StockLossPayload = serde_json::from_str(&s4).unwrap();
    assert_eq!(p4, d4);
}

#[test]
fn ida_y_vuelta_json_ventas_completas_con_pagos_mixtos_y_articulos() {
    let p = SaleCompletedPayload {
        sale: serde_json::json!({
            "id": "sale_123", "sale_number": 45, "folio": "LOM-A-00045",
            "cash_session_id": "ses_1", "customer_id": "cust_1", "order_id": null,
            "subtotal_cents": 2700, "discount_cents": 200, "total_cents": 2500,
            "paid_cents": 1000, "change_cents": 0, "payment_method": "efectivo", "note": "Cliente frecuente"
        }),
        items: vec![
            serde_json::json!({"item_id": "it_1", "product_id": "prod_1", "qty_milli": 1000,
            "unit_price_cents": 2700, "discount_cents": 200, "subtotal_cents": 2500}),
        ],
        payments: vec![
            serde_json::json!({"method": "cash", "amount_cents": 1000}),
            serde_json::json!({"method": "card", "amount_cents": 1500, "reference": "AUTH_987"}),
        ],
    };
    let s = serde_json::to_string(&p).unwrap();
    let d: SaleCompletedPayload = serde_json::from_str(&s).unwrap();
    assert_eq!(p, d);

    let cancel = SaleCancelledPayload {
        sale_id: "sale_123".into(),
        cancel_id: Some("can_1".into()),
        reason: "Cliente devolvió mercancía".into(),
        restored_stock: true,
    };
    let s_can = serde_json::to_string(&cancel).unwrap();
    let d_can: SaleCancelledPayload = serde_json::from_str(&s_can).unwrap();
    assert_eq!(cancel, d_can);

    let refund = SaleRefundedPayload {
        sale_id: "sale_123".into(),
        refund_id: "ref_1".into(),
        amount_cents: Cents(2500),
        lines: vec![SaleRefundLinePayload {
            sale_item_id: Some("item_1".into()),
            product_id: Some("prod_1".into()),
            qty_milli: Milli(1000),
            amount_cents: Cents(2500),
            restocked: true,
        }],
        method: "cash".into(),
        note: None,
        credit_cents: None,
        cash_cents: Some(Cents(2500)),
        reason_code: Some("otro".into()),
    };
    let s_ref = serde_json::to_string(&refund).unwrap();
    let d_ref: SaleRefundedPayload = serde_json::from_str(&s_ref).unwrap();
    assert_eq!(refund, d_ref);
}

#[test]
fn ida_y_vuelta_json_clientes_y_credito() {
    let p1 = CustomerUpsertedPayload {
        customer_id: "c_1".into(),
        name: "María López".into(),
        phone: Some("3312345678".into()),
        credit_limit_cents: Cents(50000),
        has_credit: true,
        tax_id: Some("LOMA800101XYZ".into()),
        tax_name: Some("MARIA LOPEZ".into()),
        tax_zip: Some("44100".into()),
        tax_regime: Some("612".into()),
        note: Some("Cliente frecuente".into()),
    };
    let s1 = serde_json::to_string(&p1).unwrap();
    let d1: CustomerUpsertedPayload = serde_json::from_str(&s1).unwrap();
    assert_eq!(p1, d1);

    let p2 = CreditOpenedPayload {
        credit_id: "cred_1".into(),
        customer_id: "c_1".into(),
        sale_id: Some("sale_123".into()),
        term_type: "plazos".into(),
        principal_cents: Cents(10000),
        down_payment_cents: Cents(0),
        installments_count: 4,
        frequency: "quincenal".into(),
        item_description: String::new(),
        notes: "4 pagos quincenales".into(),
        installments: vec![CreditInstallmentPayload {
            installment_num: 1,
            due_date: 1700000000000,
            amount_cents: Cents(2500),
        }],
    };
    let s2 = serde_json::to_string(&p2).unwrap();
    let d2: CreditOpenedPayload = serde_json::from_str(&s2).unwrap();
    assert_eq!(p2, d2);

    let p3 = CreditPaymentPayload {
        payment_id: "pay_1".into(),
        credit_id: "cred_1".into(),
        customer_id: "c_1".into(),
        amount_cents: Cents(2500),
        cash_session_id: Some("ses_1".into()),
        method: "cash".into(),
        note: String::new(),
    };
    let s3 = serde_json::to_string(&p3).unwrap();
    let d3: CreditPaymentPayload = serde_json::from_str(&s3).unwrap();
    assert_eq!(p3, d3);

    let p4 = CreditAdjustedPayload {
        adjustment_id: "adj_1".into(),
        credit_id: "cred_1".into(),
        customer_id: "c_1".into(),
        delta_cents: Cents(-2500),
        reason: "Devolución de mercancía".into(),
    };
    let s4 = serde_json::to_string(&p4).unwrap();
    let d4: CreditAdjustedPayload = serde_json::from_str(&s4).unwrap();
    assert_eq!(p4, d4);

    let p5 = PaymentReceivedPayload {
        id: "pay_legacy_1".into(),
        customer_id: "c_1".into(),
        sale_id: None,
        amount_cents: Cents(2000),
        method: "efectivo".into(),
        cash_session_id: Some("ses_1".into()),
        note: "Abono general".into(),
        created_at: 1700000000000,
        device_id: "dev_1".into(),
    };
    let s5 = serde_json::to_string(&p5).unwrap();
    let d5: PaymentReceivedPayload = serde_json::from_str(&s5).unwrap();
    assert_eq!(p5, d5);

    let p6 = LoanGrantedPayload {
        id: "loan_1".into(),
        customer_id: "c_1".into(),
        amount_cents: Cents(50000),
        due_at: Some(1700100000000),
        note: "Préstamo personal".into(),
        from_cash: true,
        cash_session_id: Some("ses_1".into()),
        created_at: 1700000000000,
        device_id: "dev_1".into(),
    };
    let s6 = serde_json::to_string(&p6).unwrap();
    let d6: LoanGrantedPayload = serde_json::from_str(&s6).unwrap();
    assert_eq!(p6, d6);

    let p7 = LoanPaymentPayload {
        id: "lp_1".into(),
        loan_id: "loan_1".into(),
        amount_cents: Cents(10000),
        method: "efectivo".into(),
        note: "Primer abono".into(),
        cash_session_id: Some("ses_1".into()),
        created_at: 1700050000000,
        device_id: "dev_1".into(),
    };
    let s7 = serde_json::to_string(&p7).unwrap();
    let d7: LoanPaymentPayload = serde_json::from_str(&s7).unwrap();
    assert_eq!(p7, d7);
}

#[test]
fn ida_y_vuelta_json_caja_gastos_y_configuracion() {
    let p1 = CashOpenedPayload {
        session_id: "ses_1".into(),
        cashier_id: "usr_1".into(),
        initial_cents: Cents(50000),
        opened_at: 1700000000000,
        note: String::new(),
    };
    let s1 = serde_json::to_string(&p1).unwrap();
    let d1: CashOpenedPayload = serde_json::from_str(&s1).unwrap();
    assert_eq!(p1, d1);

    let p2 = CashClosedPayload {
        session_id: "ses_1".into(),
        closed_by: "usr_1".into(),
        closed_at: 1700030000000,
        declared_cents: Some(Cents(85000)),
        expected_cents: Cents(85000),
        difference_cents: Cents(0),
        note: String::new(),
    };
    let s2 = serde_json::to_string(&p2).unwrap();
    let d2: CashClosedPayload = serde_json::from_str(&s2).unwrap();
    assert_eq!(p2, d2);

    let p3 = CashMovedPayload {
        move_id: "cm_1".into(),
        session_id: "ses_1".into(),
        kind: "drop".into(),
        amount_cents: Cents(30000),
        reason: "Retiro a caja fuerte".into(),
        authorized_by: Some("usr_admin".into()),
    };
    let s3 = serde_json::to_string(&p3).unwrap();
    let d3: CashMovedPayload = serde_json::from_str(&s3).unwrap();
    assert_eq!(p3, d3);

    let p4 = ExpenseRecordedPayload {
        expense_id: "exp_1".into(),
        session_id: Some("ses_1".into()),
        category: "Limpieza".into(),
        amount_cents: Cents(15000),
        description: "Detergente y bolsas".into(),
        recipient: Some("Abarrotes Don Pepe".into()),
    };
    let s4 = serde_json::to_string(&p4).unwrap();
    let d4: ExpenseRecordedPayload = serde_json::from_str(&s4).unwrap();
    assert_eq!(p4, d4);

    let p5 = ExpenseVoidedPayload {
        expense_id: "exp_1".into(),
        reason: "Registro duplicado".into(),
        voided_by: "usr_admin".into(),
        description: "BOLSAS".into(),
        amount_cents: Cents(1200),
        category: "Otro".into(),
    };
    let s5 = serde_json::to_string(&p5).unwrap();
    let d5: ExpenseVoidedPayload = serde_json::from_str(&s5).unwrap();
    assert_eq!(p5, d5);

    let p6 = SettingsUpdatedPayload {
        key: "store_name".into(),
        value: serde_json::json!("Tienda Demo"),
    };
    let s6 = serde_json::to_string(&p6).unwrap();
    let d6: SettingsUpdatedPayload = serde_json::from_str(&s6).unwrap();
    assert_eq!(p6, d6);
}

#[test]
fn ida_y_vuelta_json_nivel_d_revertir_pedidos_promos_y_licencia() {
    let p1 = RevertAppliedPayload {
        revert_id: "rev_1".into(),
        target_event_id: "ev_123".into(),
        compensation_event_ids: vec!["ev_124".into(), "ev_125".into()],
        reverted_event_ids: vec![],
        reason: "Corrección de error de cajero".into(),
    };
    let s1 = serde_json::to_string(&p1).unwrap();
    let d1: RevertAppliedPayload = serde_json::from_str(&s1).unwrap();
    assert_eq!(p1, d1);

    let p2 = OrderCreatedPayload {
        order_id: "ord_1".into(),
        kind: "layaway".into(),
        customer_id: "c_1".into(),
        total_cents: Cents(5000),
        deposit_cents: Cents(1000),
        due_date: Some(1720000000000),
        items: vec![OrderItemPayload {
            item_id: "oi_1".into(),
            product_id: Some("p_1".into()),
            name: "Mochila".into(),
            qty: Milli(1000),
            unit_price: Cents(5000),
            subtotal: Cents(5000),
        }],
        note: None,
    };
    let s2 = serde_json::to_string(&p2).unwrap();
    let d2: OrderCreatedPayload = serde_json::from_str(&s2).unwrap();
    assert_eq!(p2, d2);

    let p3 = OrderDepositAddedPayload {
        order_id: "ord_1".into(),
        deposit_id: "dep_1".into(),
        amount_cents: Cents(2000),
        method: "cash".into(),
        note: None,
    };
    let s3 = serde_json::to_string(&p3).unwrap();
    let d3: OrderDepositAddedPayload = serde_json::from_str(&s3).unwrap();
    assert_eq!(p3, d3);

    let p4 = OrderReadyPayload {
        order_id: "ord_1".into(),
        ready_at: 1710000000000,
        note: Some("En bodega estante A".into()),
    };
    let s4 = serde_json::to_string(&p4).unwrap();
    let d4: OrderReadyPayload = serde_json::from_str(&s4).unwrap();
    assert_eq!(p4, d4);

    let p5 = OrderDeliveredPayload {
        order_id: "ord_1".into(),
        delivered_at: 1715000000000,
        sale_id: Some("sale_456".into()),
        note: None,
    };
    let s5 = serde_json::to_string(&p5).unwrap();
    let d5: OrderDeliveredPayload = serde_json::from_str(&s5).unwrap();
    assert_eq!(p5, d5);

    let p6 = OrderCancelledPayload {
        order_id: "ord_1".into(),
        cancelled_at: 1716000000000,
        reason: "Cliente no recogió".into(),
        refund_amount_cents: Cents(1000),
    };
    let s6 = serde_json::to_string(&p6).unwrap();
    let d6: OrderCancelledPayload = serde_json::from_str(&s6).unwrap();
    assert_eq!(p6, d6);

    let p7 = PromoCreatedPayload {
        promo_id: "promo_1".into(),
        name: "Buen Fin 2026".into(),
        kind: "percent".into(),
        rule_payload: serde_json::json!({"percent": 15}),
        start_at: Some(1720000000000),
        end_at: Some(1720500000000),
    };
    let s7 = serde_json::to_string(&p7).unwrap();
    let d7: PromoCreatedPayload = serde_json::from_str(&s7).unwrap();
    assert_eq!(p7, d7);

    let p8 = PromoUpdatedPayload {
        promo_id: "promo_1".into(),
        fields: serde_json::json!({"name": "Gran Venta"}),
    };
    let s8 = serde_json::to_string(&p8).unwrap();
    let d8: PromoUpdatedPayload = serde_json::from_str(&s8).unwrap();
    assert_eq!(p8, d8);

    let p9 = PromoEndedPayload {
        promo_id: "promo_1".into(),
        ended_at: 1720500000000,
        reason: Some("Vencimiento normal".into()),
    };
    let s9 = serde_json::to_string(&p9).unwrap();
    let d9: PromoEndedPayload = serde_json::from_str(&s9).unwrap();
    assert_eq!(p9, d9);

    let p10 = CustomerPriceSetPayload {
        customer_id: "c_1".into(),
        product_id: "p_1".into(),
        special_price_cents: Cents(2000),
    };
    let s10 = serde_json::to_string(&p10).unwrap();
    let d10: CustomerPriceSetPayload = serde_json::from_str(&s10).unwrap();
    assert_eq!(p10, d10);

    let p11 = LicenseInstalledPayload {
        license_key: "ZYRA-PRO-1234".into(),
        plan: "comercial".into(),
        valid_until: 1800000000000,
        signature: "sig_abc".into(),
    };
    let s11 = serde_json::to_string(&p11).unwrap();
    let d11: LicenseInstalledPayload = serde_json::from_str(&s11).unwrap();
    assert_eq!(p11, d11);
}
