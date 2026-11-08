//! Pruebas de inventario, entradas de stock y estrategias de precio (R13–R17).
//! Portadas directamente de `test_stock_service.py` y `test_unknown_cost.py` de Zyra.

use pos_core::auth::{Actor, Role};
use pos_core::ops::{
    adjust_stock, cancel_pending_price, change_price, create_sale, loss_stock, receive_stock,
    upsert_product, AdjustStockInput, LossStockInput, ProductInput, ReceiveStockInput, SaleInput,
    SaleItemInput, PAYMENT_CASH,
};
use pos_core::queries::{
    find_product, get_current_stock, get_price_info, get_product, list_price_changes,
    list_stock_moves, suggest_last_known_cost,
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

fn sample_product(name: &str, barcode: &str, price_cents: i64, stock_units: i64) -> ProductInput {
    ProductInput {
        id: None,
        barcode: Some(barcode.to_string()),
        internal_code: None,
        name: name.to_string(),
        category: Some("Abarrotes".to_string()),
        price_cents,
        cost_cents: Some(1200), // $12.00
        unit: Some("PIEZA".to_string()),
        stock_min_milli: Some(5000),
        active: Some(true),
        barcodes: None,
        initial_stock_milli: Some(stock_units * 1000),
        sat_key: None,
        sat_unit: None,
    }
}

fn sell_units(store: &mut Store, actor: &Actor, prod_id: &str, units: i64, unit_price: i64) {
    let total = units * unit_price;
    create_sale(
        actor,
        store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id.to_string()),
                code: None,
                name: None,
                qty_milli: units * 1000,
                unit_price_cents: unit_price,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: PAYMENT_CASH.to_string(),
            paid_cents: total,
            customer_id: None,
            payments: None,
            note: String::new(),
            discount_cents: 0,
        },
    )
    .unwrap();
}

// R13, R14
#[test]
fn entrada_suma_stock() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(
        &owner,
        &mut store,
        sample_product("Refresco", "1001", 2000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    receive_stock(
        &owner,
        &mut store,
        ReceiveStockInput {
            product_id: prod_id.to_string(),
            qty_milli: 5000,
            unit_cost_cents: Some(1300),
            price_strategy: Some("KEEP".to_string()),
            new_price_cents: None,
            supplier: Some("Distribuidora".to_string()),
            reference: Some("FAC-001".to_string()),
            note: None,
            reason: Some("compra".to_string()),
        },
    )
    .unwrap();

    let stock = get_current_stock(&store.conn, prod_id).unwrap();
    assert_eq!(stock, 15000);
}

// R14, R17
#[test]
fn entrada_queda_firmada_por_el_usuario() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(
        &owner,
        &mut store,
        sample_product("Refresco", "1001", 2000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    receive_stock(
        &owner,
        &mut store,
        ReceiveStockInput {
            product_id: prod_id.to_string(),
            qty_milli: 5000,
            unit_cost_cents: Some(1300),
            price_strategy: Some("KEEP".to_string()),
            new_price_cents: None,
            supplier: Some("Distribuidora".to_string()),
            reference: Some("FAC-001".to_string()),
            note: Some("Entrada normal".to_string()),
            reason: Some("compra".to_string()),
        },
    )
    .unwrap();

    let moves = list_stock_moves(&store.conn, Some(prod_id), 10).unwrap();
    // Inicial + Entrada
    assert_eq!(moves.len(), 2);
    assert_eq!(moves[0]["delta_milli"], 5000);
    assert_eq!(moves[0]["reason"], "compra");
    assert_eq!(moves[0]["ref_id"], "FAC-001");
}

// R48
#[test]
fn cajero_no_puede_registrar_entradas() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();
    let cashier = cashier_actor();

    let p = upsert_product(
        &owner,
        &mut store,
        sample_product("Refresco", "1001", 2000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    let err = receive_stock(
        &cashier,
        &mut store,
        ReceiveStockInput {
            product_id: prod_id.to_string(),
            qty_milli: 100000,
            unit_cost_cents: None,
            price_strategy: None,
            new_price_cents: None,
            supplier: None,
            reference: None,
            note: None,
            reason: None,
        },
    )
    .unwrap_err();

    assert!(err.to_string().contains("no tiene permiso"));
}

// R16
#[test]
fn no_se_puede_dejar_stock_negativo_por_merma() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(
        &owner,
        &mut store,
        sample_product("Refresco", "1001", 2000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    let err = loss_stock(
        &owner,
        &mut store,
        LossStockInput {
            product_id: prod_id.to_string(),
            qty_milli: 50000,
            reason: Some("caducado".to_string()),
            note: None,
        },
    )
    .unwrap_err();

    assert!(err.to_string().contains("sólo hay 10"));
}

// R16
#[test]
fn merma_siempre_resta() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(
        &owner,
        &mut store,
        sample_product("Refresco", "1001", 2000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    loss_stock(
        &owner,
        &mut store,
        LossStockInput {
            product_id: prod_id.to_string(),
            qty_milli: 3000,
            reason: Some("caducado".to_string()),
            note: None,
        },
    )
    .unwrap();

    let stock = get_current_stock(&store.conn, prod_id).unwrap();
    assert_eq!(stock, 7000);
}

// R13
#[test]
fn precio_mantener_actualiza_el_costo_pero_no_el_precio() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(
        &owner,
        &mut store,
        sample_product("Refresco", "1001", 2000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    receive_stock(
        &owner,
        &mut store,
        ReceiveStockInput {
            product_id: prod_id.to_string(),
            qty_milli: 5000,
            unit_cost_cents: Some(1600),
            price_strategy: Some("KEEP".to_string()),
            new_price_cents: None,
            supplier: None,
            reference: None,
            note: None,
            reason: None,
        },
    )
    .unwrap();

    let prod = get_product(&store.conn, prod_id).unwrap().unwrap();
    assert_eq!(prod["price_cents"], 2000);
    assert_eq!(prod["cost_cents"], 1600);
}

// R13, R17
#[test]
fn precio_a_todo_el_stock_sube_de_inmediato() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(
        &owner,
        &mut store,
        sample_product("Refresco", "1001", 2000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    receive_stock(
        &owner,
        &mut store,
        ReceiveStockInput {
            product_id: prod_id.to_string(),
            qty_milli: 5000,
            unit_cost_cents: Some(1600),
            price_strategy: Some("ALL".to_string()),
            new_price_cents: Some(2600),
            supplier: None,
            reference: None,
            note: None,
            reason: None,
        },
    )
    .unwrap();

    let prod = get_product(&store.conn, prod_id).unwrap().unwrap();
    assert_eq!(prod["price_cents"], 2600);
    assert_eq!(prod["has_pending_price"], false);
}

// R13 (Port de test_precio_solo_nuevo_espera_a_que_se_agote_lo_viejo tal cual)
#[test]
fn test_precio_solo_nuevo_espera_a_que_se_agote_lo_viejo() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    // 10 piezas a $20
    let p = upsert_product(
        &owner,
        &mut store,
        sample_product("Refresco", "1001", 2000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    // Entrada de 5 piezas a costo $16 con precio programado $26
    receive_stock(
        &owner,
        &mut store,
        ReceiveStockInput {
            product_id: prod_id.to_string(),
            qty_milli: 5000,
            unit_cost_cents: Some(1600),
            price_strategy: Some("NEW_ONLY".to_string()),
            new_price_cents: Some(2600),
            supplier: None,
            reference: None,
            note: None,
            reason: None,
        },
    )
    .unwrap();

    let updated = find_product(&store.conn, "1001").unwrap().unwrap();
    assert_eq!(updated["stock_milli"], 15000);
    assert_eq!(
        updated["price_cents"], 2000,
        "el stock viejo se sigue vendiendo a $20"
    );
    assert_eq!(updated["has_pending_price"], true);
    assert_eq!(updated["next_price_cents"], 2600);
    assert_eq!(updated["next_price_at_stock_milli"], 10000);

    // Vender 4 piezas: sigue a precio viejo hasta tocar las 10 originales
    sell_units(&mut store, &owner, prod_id, 4, 2000);
    let after_4 = find_product(&store.conn, "1001").unwrap().unwrap();
    assert_eq!(after_4["price_cents"], 2000);
    assert_eq!(after_4["stock_milli"], 11000);

    // Vender 1 pieza: stock llega a 10 -> se activa el precio nuevo (R13)
    sell_units(&mut store, &owner, prod_id, 1, 2000);
    let final_prod = find_product(&store.conn, "1001").unwrap().unwrap();
    assert_eq!(final_prod["stock_milli"], 10000);
    assert_eq!(final_prod["price_cents"], 2600);
    assert_eq!(final_prod["has_pending_price"], false);

    // Una vez activo, el precio nuevo no se desactiva aunque el stock vuelva a subir (R13)
    receive_stock(
        &owner,
        &mut store,
        ReceiveStockInput {
            product_id: prod_id.to_string(),
            qty_milli: 10000,
            unit_cost_cents: None,
            price_strategy: Some("KEEP".to_string()),
            new_price_cents: None,
            supplier: None,
            reference: None,
            note: None,
            reason: None,
        },
    )
    .unwrap();

    let re_stocked = find_product(&store.conn, "1001").unwrap().unwrap();
    assert_eq!(re_stocked["stock_milli"], 20000);
    assert_eq!(
        re_stocked["price_cents"], 2600,
        "el precio activado no se revierte al subir stock"
    );
}

// R17
#[test]
fn cambio_de_precio_sin_entrada() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(
        &owner,
        &mut store,
        sample_product("Refresco", "1001", 2000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    change_price(&owner, &mut store, prod_id, 2500, "ALL", "INFLACIÓN").unwrap();

    let prod = get_product(&store.conn, prod_id).unwrap().unwrap();
    assert_eq!(prod["price_cents"], 2500);

    let history = list_price_changes(&store.conn, Some(prod_id), 10).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0]["price_cents"], 2500);
    assert_eq!(history[0]["old_price_cents"], 2000);
    assert_eq!(history[0]["reason"], "INFLACIÓN");
}

// R13
#[test]
fn cancelar_un_precio_programado() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(
        &owner,
        &mut store,
        sample_product("Refresco", "1001", 2000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    receive_stock(
        &owner,
        &mut store,
        ReceiveStockInput {
            product_id: prod_id.to_string(),
            qty_milli: 5000,
            unit_cost_cents: None,
            price_strategy: Some("NEW_ONLY".to_string()),
            new_price_cents: Some(2600),
            supplier: None,
            reference: None,
            note: None,
            reason: None,
        },
    )
    .unwrap();

    cancel_pending_price(&owner, &mut store, prod_id).unwrap();

    let info = get_price_info(&store.conn, prod_id).unwrap();
    assert_eq!(info["has_pending_price"], false);
    assert_eq!(info["current_price_cents"], 2000);
}

// R14
#[test]
fn ajuste_por_conteo_fisico() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(
        &owner,
        &mut store,
        sample_product("Refresco", "1001", 2000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    adjust_stock(
        &owner,
        &mut store,
        AdjustStockInput {
            product_id: prod_id.to_string(),
            counted_milli: 7000,
            note: Some("Conteo físico".to_string()),
            reason: None,
        },
    )
    .unwrap();

    let stock = get_current_stock(&store.conn, prod_id).unwrap();
    assert_eq!(stock, 7000);
}

// R14
#[test]
fn ajuste_que_coincide_no_hace_nada() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(
        &owner,
        &mut store,
        sample_product("Refresco", "1001", 2000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    let err = adjust_stock(
        &owner,
        &mut store,
        AdjustStockInput {
            product_id: prod_id.to_string(),
            counted_milli: 10000,
            note: None,
            reason: None,
        },
    )
    .unwrap_err();

    assert!(err.to_string().contains("coincide con el sistema"));
}

// R13
#[test]
fn entrada_con_precio_nuevo_exige_el_precio() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(
        &owner,
        &mut store,
        sample_product("Refresco", "1001", 2000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    let err = receive_stock(
        &owner,
        &mut store,
        ReceiveStockInput {
            product_id: prod_id.to_string(),
            qty_milli: 5000,
            unit_cost_cents: None,
            price_strategy: Some("ALL".to_string()),
            new_price_cents: None,
            supplier: None,
            reference: None,
            note: None,
            reason: None,
        },
    )
    .unwrap_err();

    assert!(err.to_string().contains("Falta el precio de venta nuevo"));
}

// R14
#[test]
fn compra_no_acepta_cantidad_negativa() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p = upsert_product(
        &owner,
        &mut store,
        sample_product("Refresco", "1001", 2000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    let err = receive_stock(
        &owner,
        &mut store,
        ReceiveStockInput {
            product_id: prod_id.to_string(),
            qty_milli: -5000,
            unit_cost_cents: None,
            price_strategy: None,
            new_price_cents: None,
            supplier: None,
            reference: None,
            note: None,
            reason: None,
        },
    )
    .unwrap_err();

    assert!(err.to_string().contains("cantidad negativa"));
}

// R13 (test_unknown_cost.py)
#[test]
fn costo_desconocido_no_se_vuelve_cero_y_se_sugiere_ultimo_costo() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let mut prod_input = sample_product("Tortilla", "2001", 3000, 10);
    prod_input.cost_cents = None;
    let p = upsert_product(&owner, &mut store, prod_input).unwrap();
    let prod_id = p["id"].as_str().unwrap();

    let prod = get_product(&store.conn, prod_id).unwrap().unwrap();
    assert_eq!(prod["cost_cents"], serde_json::Value::Null);

    // Sugerencia de costo previo para jamón
    assert_eq!(suggest_last_known_cost(&store.conn, "JAMON").unwrap(), None);

    let mut jamon_input = sample_product("Jamon de Pavo", "2002", 5000, 10);
    jamon_input.cost_cents = Some(3150);
    upsert_product(&owner, &mut store, jamon_input).unwrap();

    // Sin importar mayúsculas ni acentos
    let suggested = suggest_last_known_cost(&store.conn, "jamón de pavo").unwrap();
    assert_eq!(suggested, Some(3150));
}

// R13: Precio NEW_ONLY se activa cuando stock_moves consumen el stock anterior
#[test]
fn precio_new_only_se_activa_con_orden_causal_de_movimientos() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    // 10 piezas a $20.00
    let p = upsert_product(
        &owner,
        &mut store,
        sample_product("Galletas", "3002", 2000, 10),
    )
    .unwrap();
    let prod_id = p["id"].as_str().unwrap();

    // Programar cambio NEW_ONLY a $25.00 para entrar después de liquidar las 10 piezas existentes
    receive_stock(
        &owner,
        &mut store,
        ReceiveStockInput {
            product_id: prod_id.to_string(),
            qty_milli: 5000, // 5 piezas nuevas
            unit_cost_cents: Some(1500),
            price_strategy: Some("NEW_ONLY".to_string()),
            new_price_cents: Some(2500),
            supplier: None,
            reference: None,
            note: None,
            reason: Some("compra".to_string()),
        },
    )
    .unwrap();

    // Precio vigente sigue siendo $20.00 porque aún hay 15 piezas en stock (umbral es 10 piezas)
    let p_info = get_price_info(&store.conn, prod_id).unwrap();
    assert_eq!(p_info["current_price_cents"], 2000);
    assert_eq!(p_info["has_pending_price"], true);
    assert_eq!(p_info["next_price_cents"], 2500);

    // Vendemos 5 piezas: stock baja a 10 piezas (alcanza el umbral de activación)
    create_sale(
        &owner,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(prod_id.to_string()),
                code: None,
                name: None,
                qty_milli: 5000,
                unit_price_cents: 2000,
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

    // Ahora el precio nuevo de $25.00 debe estar activo (R13)
    let p_info_after = get_price_info(&store.conn, prod_id).unwrap();
    assert_eq!(p_info_after["current_price_cents"], 2500);
}
