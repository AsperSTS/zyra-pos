//! Pruebas de promociones y precios de clientes (R71, R21).

use pos_core::auth::{Actor, Role};
use pos_core::dto::promotions::{CreatePromotionInput, EndPromotionInput, SetCustomerPriceInput};
use pos_core::ops::{
    create_promotion, create_sale, end_promotion, open_cash, quote_cart, set_customer_price,
    upsert_customer, upsert_product, CustomerInput, ProductInput, QuoteCartInput, QuoteItemInput,
    SaleInput, SaleItemInput,
};
use pos_core::queries::{get_sale, list_promotions};
use pos_core::Store;
use serde_json::json;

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

fn add_catalog_product(store: &mut Store, name: &str, price_cents: i64) -> String {
    let owner = owner_actor();
    let prod = upsert_product(
        &owner,
        store,
        ProductInput {
            id: None,
            barcode: Some(format!("750{}", pos_core::now_ms() % 10000000)),
            internal_code: None,
            name: name.into(),
            category: Some("General".into()),
            price_cents,
            cost_cents: Some(price_cents / 2),
            unit: Some("PZA".into()),
            stock_min_milli: Some(0),
            active: Some(true),
            barcodes: None,
            initial_stock_milli: Some(100_000),
            sat_key: None,
            sat_unit: None,
        },
    )
    .unwrap();
    prod["id"].as_str().unwrap().to_string()
}

// R71: Promoción 2x1 aplica descuento correcto en cotización
#[test]
fn promocion_2x1_aplica_descuento_correcto_en_quote_cart() {
    let (mut store, _) = setup_store_and_customer();
    let owner = owner_actor();
    let pid = add_catalog_product(&mut store, "Camisa Polo", 2000); // $20.00 c/u

    create_promotion(
        &owner,
        &mut store,
        CreatePromotionInput {
            name: "2x1 Camisas".into(),
            kind: "n_por_m".into(),
            rule_payload: json!({ "buy": 2, "pay": 1 }),
            start_at: None,
            end_at: None,
            product_ids: vec![pid.clone()],
        },
    )
    .unwrap();

    // Comprar 2 piezas: 1 gratis (descuento $20.00, total a pagar $20.00)
    let q2 = quote_cart(
        &store.conn,
        &QuoteCartInput {
            items: vec![QuoteItemInput {
                product_id: Some(pid.clone()),
                code: None,
                name: Some("Camisa Polo".into()),
                qty_milli: 2000,
                price_override_cents: None,
                discount: None,
                unit: None,
            }],
            cart_discount: None,
            customer_id: None,
        },
        store.clock.now_ms(),
    )
    .unwrap();

    assert_eq!(q2["grossCents"], 4000);
    assert_eq!(q2["lineDiscountCents"], 2000);
    assert_eq!(q2["totalCents"], 2000);
    assert_eq!(q2["lines"][0]["promoName"], "2x1 Camisas");

    // Comprar 3 piezas: 1 gratis y 2 pagadas (total $40.00)
    let q3 = quote_cart(
        &store.conn,
        &QuoteCartInput {
            items: vec![QuoteItemInput {
                product_id: Some(pid.clone()),
                code: None,
                name: Some("Camisa Polo".into()),
                qty_milli: 3000,
                price_override_cents: None,
                discount: None,
                unit: None,
            }],
            cart_discount: None,
            customer_id: None,
        },
        store.clock.now_ms(),
    )
    .unwrap();

    assert_eq!(q3["grossCents"], 6000);
    assert_eq!(q3["lineDiscountCents"], 2000);
    assert_eq!(q3["totalCents"], 4000);
}

// R71: Promoción 3x2 aplica descuento correcto en cotización
#[test]
fn promocion_3x2_aplica_descuento_correcto_en_quote_cart() {
    let (mut store, _) = setup_store_and_customer();
    let owner = owner_actor();
    let pid = add_catalog_product(&mut store, "Libreta Profesional", 1000); // $10.00 c/u

    create_promotion(
        &owner,
        &mut store,
        CreatePromotionInput {
            name: "3x2 Libretas".into(),
            kind: "n_por_m".into(),
            rule_payload: json!({ "buy": 3, "pay": 2 }),
            start_at: None,
            end_at: None,
            product_ids: vec![pid.clone()],
        },
    )
    .unwrap();

    // Comprar 3 piezas: 1 gratis (descuento $10.00, total $20.00)
    let q3 = quote_cart(
        &store.conn,
        &QuoteCartInput {
            items: vec![QuoteItemInput {
                product_id: Some(pid.clone()),
                code: None,
                name: Some("Libreta Profesional".into()),
                qty_milli: 3000,
                price_override_cents: None,
                discount: None,
                unit: None,
            }],
            cart_discount: None,
            customer_id: None,
        },
        store.clock.now_ms(),
    )
    .unwrap();

    assert_eq!(q3["grossCents"], 3000);
    assert_eq!(q3["lineDiscountCents"], 1000);
    assert_eq!(q3["totalCents"], 2000);

    // Comprar 6 piezas: 2 gratis (descuento $20.00, total $40.00)
    let q6 = quote_cart(
        &store.conn,
        &QuoteCartInput {
            items: vec![QuoteItemInput {
                product_id: Some(pid.clone()),
                code: None,
                name: Some("Libreta Profesional".into()),
                qty_milli: 6000,
                price_override_cents: None,
                discount: None,
                unit: None,
            }],
            cart_discount: None,
            customer_id: None,
        },
        store.clock.now_ms(),
    )
    .unwrap();

    assert_eq!(q6["grossCents"], 6000);
    assert_eq!(q6["lineDiscountCents"], 2000);
    assert_eq!(q6["totalCents"], 4000);
}

// R71: Mayoreo desde 12 piezas aplica precio especial
#[test]
fn promocion_mayoreo_desde_12_piezas_aplica_precio_especial() {
    let (mut store, _) = setup_store_and_customer();
    let owner = owner_actor();
    let pid = add_catalog_product(&mut store, "Taza Cerámica", 5000); // Regular $50.00

    create_promotion(
        &owner,
        &mut store,
        CreatePromotionInput {
            name: "Mayoreo Tazas".into(),
            kind: "wholesale".into(),
            rule_payload: json!({
                "min_qty_milli": 12000,
                "wholesale_price_cents": 4000 // $40.00 c/u desde 12 piezas
            }),
            start_at: None,
            end_at: None,
            product_ids: vec![pid.clone()],
        },
    )
    .unwrap();

    // Comprar 10 piezas: precio normal $50.00 (sin descuento)
    let q10 = quote_cart(
        &store.conn,
        &QuoteCartInput {
            items: vec![QuoteItemInput {
                product_id: Some(pid.clone()),
                code: None,
                name: Some("Taza Cerámica".into()),
                qty_milli: 10000,
                price_override_cents: None,
                discount: None,
                unit: None,
            }],
            cart_discount: None,
            customer_id: None,
        },
        store.clock.now_ms(),
    )
    .unwrap();

    assert_eq!(q10["grossCents"], 50000);
    assert_eq!(q10["lineDiscountCents"], 0);
    assert_eq!(q10["totalCents"], 50000);
    assert!(q10["lines"][0]["promoName"].is_null());

    // Comprar 12 piezas: aplica mayoreo a $40.00 c/u -> total $480.00, descuento $120.00
    let q12 = quote_cart(
        &store.conn,
        &QuoteCartInput {
            items: vec![QuoteItemInput {
                product_id: Some(pid.clone()),
                code: None,
                name: Some("Taza Cerámica".into()),
                qty_milli: 12000,
                price_override_cents: None,
                discount: None,
                unit: None,
            }],
            cart_discount: None,
            customer_id: None,
        },
        store.clock.now_ms(),
    )
    .unwrap();

    assert_eq!(q12["grossCents"], 60000);
    assert_eq!(q12["lineDiscountCents"], 12000);
    assert_eq!(q12["totalCents"], 48000);
    assert_eq!(q12["lines"][0]["promoName"], "Mayoreo Tazas");
}

// R71: Precio especial por cliente aplica en cotización
#[test]
fn promocion_precio_especial_cliente_aplica_en_quote_cart() {
    let (mut store, cust_id) = setup_store_and_customer();
    let owner = owner_actor();
    let pid = add_catalog_product(&mut store, "Aceite Motor", 2500); // Regular $25.00

    // Establecer precio especial de $15.00 para María López
    set_customer_price(
        &owner,
        &mut store,
        SetCustomerPriceInput {
            customer_id: cust_id.clone(),
            product_id: pid.clone(),
            special_price_cents: 1500,
        },
    )
    .unwrap();

    // Cotizar con cliente: aplica precio especial $15.00 (descuento $10.00)
    let q_cust = quote_cart(
        &store.conn,
        &QuoteCartInput {
            items: vec![QuoteItemInput {
                product_id: Some(pid.clone()),
                code: None,
                name: Some("Aceite Motor".into()),
                qty_milli: 1000,
                price_override_cents: None,
                discount: None,
                unit: None,
            }],
            cart_discount: None,
            customer_id: Some(cust_id),
        },
        store.clock.now_ms(),
    )
    .unwrap();

    assert_eq!(q_cust["grossCents"], 2500);
    assert_eq!(q_cust["lineDiscountCents"], 1000);
    assert_eq!(q_cust["totalCents"], 1500);

    // Cotizar sin cliente: aplica precio regular $25.00
    let q_anon = quote_cart(
        &store.conn,
        &QuoteCartInput {
            items: vec![QuoteItemInput {
                product_id: Some(pid.clone()),
                code: None,
                name: Some("Aceite Motor".into()),
                qty_milli: 1000,
                price_override_cents: None,
                discount: None,
                unit: None,
            }],
            cart_discount: None,
            customer_id: None,
        },
        store.clock.now_ms(),
    )
    .unwrap();

    assert_eq!(q_anon["grossCents"], 2500);
    assert_eq!(q_anon["lineDiscountCents"], 0);
    assert_eq!(q_anon["totalCents"], 2500);
}

// R71: Entre múltiples promociones aplica la que deja el precio más bajo
#[test]
fn promocion_elige_la_que_deja_el_precio_mas_bajo_entre_multiples_promociones() {
    let (mut store, _) = setup_store_and_customer();
    let owner = owner_actor();
    let pid = add_catalog_product(&mut store, "Pantalón Mezclilla", 3000); // Regular $30.00

    // Promoción A: 3x2 (descuento 33.3%, pagas $60 por 3)
    create_promotion(
        &owner,
        &mut store,
        CreatePromotionInput {
            name: "3x2 Pantalones".into(),
            kind: "n_por_m".into(),
            rule_payload: json!({ "buy": 3, "pay": 2 }),
            start_at: None,
            end_at: None,
            product_ids: vec![pid.clone()],
        },
    )
    .unwrap();

    // Promoción B: Mayoreo desde 3 piezas a $18.00 c/u (descuento 40%, pagas $54 por 3)
    create_promotion(
        &owner,
        &mut store,
        CreatePromotionInput {
            name: "Mayoreo Pantalones".into(),
            kind: "wholesale".into(),
            rule_payload: json!({
                "min_qty_milli": 3000,
                "wholesale_price_cents": 1800
            }),
            start_at: None,
            end_at: None,
            product_ids: vec![pid.clone()],
        },
    )
    .unwrap();

    let q = quote_cart(
        &store.conn,
        &QuoteCartInput {
            items: vec![QuoteItemInput {
                product_id: Some(pid.clone()),
                code: None,
                name: Some("Pantalón Mezclilla".into()),
                qty_milli: 3000,
                price_override_cents: None,
                discount: None,
                unit: None,
            }],
            cart_discount: None,
            customer_id: None,
        },
        store.clock.now_ms(),
    )
    .unwrap();

    // Debe haber ganado el mayoreo (deja total $54.00, descuento $36.00)
    assert_eq!(q["grossCents"], 9000);
    assert_eq!(q["lineDiscountCents"], 3600);
    assert_eq!(q["totalCents"], 5400);
    assert_eq!(q["lines"][0]["promoName"], "Mayoreo Pantalones");
}

// R21, R71: Nunca deja una línea en 0
#[test]
fn promocion_nunca_deja_una_linea_en_cero() {
    let (mut store, _) = setup_store_and_customer();
    let owner = owner_actor();
    let pid = add_catalog_product(&mut store, "Llavero", 1000);

    // Intentar crear 1x0 (buy 1 pay 0) debe fallar en validación
    let err = create_promotion(
        &owner,
        &mut store,
        CreatePromotionInput {
            name: "Llavero Gratis".into(),
            kind: "n_por_m".into(),
            rule_payload: json!({ "buy": 1, "pay": 0 }),
            start_at: None,
            end_at: None,
            product_ids: vec![pid.clone()],
        },
    );
    assert!(err.is_err());

    // Intentar precio de mayoreo en 0 debe fallar en validación
    let err_ws = create_promotion(
        &owner,
        &mut store,
        CreatePromotionInput {
            name: "Mayoreo Cero".into(),
            kind: "wholesale".into(),
            rule_payload: json!({
                "min_qty_milli": 1000,
                "wholesale_price_cents": 0
            }),
            start_at: None,
            end_at: None,
            product_ids: vec![pid],
        },
    );
    assert!(err_ws.is_err());
}

// R71: Venta completa congela promoción y se muestra en ticket y detalle
#[test]
fn venta_completa_congela_promocion_y_se_muestra_en_ticket_y_detalle() {
    let (mut store, _) = setup_store_and_customer();
    let owner = owner_actor();
    let cashier = cashier_actor();

    open_cash(&cashier, &mut store, 50000, "Turno inicial").unwrap();
    let pid = add_catalog_product(&mut store, "Gorra Bordada", 2000);

    let promo = create_promotion(
        &owner,
        &mut store,
        CreatePromotionInput {
            name: "2x1 Gorras".into(),
            kind: "n_por_m".into(),
            rule_payload: json!({ "buy": 2, "pay": 1 }),
            start_at: None,
            end_at: None,
            product_ids: vec![pid.clone()],
        },
    )
    .unwrap();
    let promo_id = promo["id"].as_str().unwrap().to_string();

    let sale = create_sale(
        &cashier,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(pid),
                code: Some("GORRA-01".into()),
                name: Some("Gorra Bordada".into()),
                qty_milli: 2000,
                unit_price_cents: 2000,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: "efectivo".into(),
            paid_cents: 2000,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: "".into(),
        },
    )
    .unwrap();

    let sale_id = sale["id"].as_str().unwrap();
    let sale_detail = get_sale(&store.conn, sale_id).unwrap().unwrap();
    let item = &sale_detail["items"][0];

    assert_eq!(item["promo_id"], promo_id);
    assert_eq!(item["promo_name"], "2x1 Gorras");
    assert_eq!(item["discount_cents"], 2000);
    assert_eq!(item["subtotal_cents"], 2000);
}

// R71: Promoción finalizada deja de aplicar en cotización
#[test]
fn promocion_finalizada_deja_de_aplicar_en_cotizacion() {
    let (mut store, _) = setup_store_and_customer();
    let owner = owner_actor();
    let pid = add_catalog_product(&mut store, "Reloj Despertador", 3000);

    let promo = create_promotion(
        &owner,
        &mut store,
        CreatePromotionInput {
            name: "2x1 Relojes".into(),
            kind: "n_por_m".into(),
            rule_payload: json!({ "buy": 2, "pay": 1 }),
            start_at: None,
            end_at: None,
            product_ids: vec![pid.clone()],
        },
    )
    .unwrap();
    let promo_id = promo["id"].as_str().unwrap().to_string();

    // Activa: aplica 2x1
    let q_activa = quote_cart(
        &store.conn,
        &QuoteCartInput {
            items: vec![QuoteItemInput {
                product_id: Some(pid.clone()),
                code: None,
                name: Some("Reloj Despertador".into()),
                qty_milli: 2000,
                price_override_cents: None,
                discount: None,
                unit: None,
            }],
            cart_discount: None,
            customer_id: None,
        },
        store.clock.now_ms(),
    )
    .unwrap();
    assert_eq!(q_activa["totalCents"], 3000);

    // Finalizar promoción
    end_promotion(
        &owner,
        &mut store,
        EndPromotionInput {
            promo_id,
            reason: Some("Fin de temporada".into()),
        },
    )
    .unwrap();

    let all_promos = list_promotions(&store.conn, store.clock.now_ms()).unwrap();
    assert_eq!(all_promos.len(), 1);
    assert!(!all_promos[0].is_active);

    // Cotizar de nuevo: precio regular sin descuento
    let q_inactiva = quote_cart(
        &store.conn,
        &QuoteCartInput {
            items: vec![QuoteItemInput {
                product_id: Some(pid),
                code: None,
                name: Some("Reloj Despertador".into()),
                qty_milli: 2000,
                price_override_cents: None,
                discount: None,
                unit: None,
            }],
            cart_discount: None,
            customer_id: None,
        },
        store.clock.now_ms(),
    )
    .unwrap();
    assert_eq!(q_inactiva["totalCents"], 6000);
    assert_eq!(q_inactiva["lineDiscountCents"], 0);
}

#[test]
fn promocion_con_reglas_invalidas_explica_el_motivo_y_acepta_nombres_viejos() {
    let (mut store, _) = setup_store_and_customer();
    let owner = owner_actor();
    let pid = add_catalog_product(&mut store, "Camisa Polo", 2000);
    let mut intentar = |nombre: &str, tipo: &str, regla: serde_json::Value| {
        create_promotion(
            &owner,
            &mut store,
            CreatePromotionInput {
                name: nombre.into(),
                kind: tipo.into(),
                rule_payload: regla,
                start_at: None,
                end_at: None,
                product_ids: vec![pid.clone()],
            },
        )
        .map_err(|e| e.to_string())
    };

    assert!(intentar("  ", "n_por_m", json!({"buy": 2, "pay": 1}))
        .unwrap_err()
        .contains("nombre"));
    assert!(intentar("x", "n_por_m", json!({"pay": 1}))
        .unwrap_err()
        .contains("cantidad a comprar"));
    assert!(intentar("x", "n_por_m", json!({"buy": 2}))
        .unwrap_err()
        .contains("cantidad a pagar"));
    assert!(intentar("x", "n_por_m", json!({"buy": 2, "pay": 2}))
        .unwrap_err()
        .contains("mayor a la cantidad a pagar"));
    assert!(intentar("x", "n_por_m", json!({"buy": 2, "pay": 0}))
        .unwrap_err()
        .contains("mayor a la cantidad a pagar"));
    assert!(intentar("x", "mayoreo", json!({"unit_price_cents": 100}))
        .unwrap_err()
        .contains("cantidad mínima"));
    assert!(intentar("x", "mayoreo", json!({"min_qty": 5000}))
        .unwrap_err()
        .contains("precio unitario"));
    assert!(intentar(
        "x",
        "wholesale",
        json!({"min_qty_milli": 0, "wholesale_price_cents": 100})
    )
    .unwrap_err()
    .contains("mayores a cero"));
    assert!(intentar(
        "x",
        "customer_price",
        json!({"customer_id": " ", "special_price_cents": 100})
    )
    .unwrap_err()
    .contains("cliente y un precio"));
    assert!(intentar(
        "x",
        "customer_price",
        json!({"customer_id": "C", "special_price_cents": 0})
    )
    .unwrap_err()
    .contains("cliente y un precio"));
    assert!(intentar("x", "descuento_loco", json!({}))
        .unwrap_err()
        .contains("no reconocido"));

    // Los nombres de campo antiguos siguen valiendo.
    intentar("2x1 viejo", "n_por_m", json!({"buy_qty": 2, "pay_qty": 1})).unwrap();
    intentar(
        "mayoreo viejo",
        "mayoreo",
        json!({"min_qty": 5000, "unit_price_cents": 1500}),
    )
    .unwrap();
}
