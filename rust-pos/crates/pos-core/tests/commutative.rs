//! Pruebas de conmutatividad y convergencia ante desorden de entrega (B1, B2, B18).

use serde_json::json;

use pos_core::events::NewEvent;
use pos_core::queries::{cash_status, find_product, get_sale};
use pos_core::store::Store;

#[test]
fn cancelacion_antes_de_completar_da_mismo_estado_que_orden_normal() {
    // // R27: Cancelación conmutativa. El orden de llegada no altera el stock ni el estado.
    let mut dev_normal = Store::open_memory("Dev-Normal").unwrap();
    let mut dev_inverso = Store::open_memory("Dev-Inverso").unwrap();

    // 1. Crear producto con stock inicial de 10 piezas (10,000 milli) en dev_normal y sincronizar
    let prod_created = NewEvent {
        kind: "product.created".to_string(),
        payload: json!({
            "product_id": "prod_1",
            "barcode": "7500000001",
            "internal_code": "P001",
            "name": "CUADERNO PROFESIONAL",
            "search_name": "cuaderno profesional",
            "category": "Papeleria",
            "unit": "PIEZA",
            "price_cents": 2500,
            "cost_cents": 1500,
            "stock_min_milli": 1000,
            "active": true
        }),
    };
    let stock_init = NewEvent {
        kind: "stock.received".to_string(),
        payload: json!({
            "product_id": "prod_1",
            "delta_milli": 10000,
            "reason": "inicial"
        }),
    };
    let init_events = dev_normal
        .emit_batch(None, vec![prod_created, stock_init])
        .unwrap();
    dev_inverso.import(&init_events).unwrap();

    // 2. Venta de 2 piezas (2,000 milli)
    let sale_ev = NewEvent {
        kind: "sale.completed".to_string(),
        payload: json!({
            "sale_id": "sale_1",
            "sale_number": 1,
            "folio": "DEV-00001",
            "cash_session_id": null,
            "customer_id": null,
            "order_id": null,
            "payments": [{"method": "efectivo", "amount": 5000}],
            "cash_received": 5000,
            "change": 0,
            "discount": 0,
            "total": 5000,
            "note": "",
            "items": [{
                "item_id": "item_1",
                "product_id": "prod_1",
                "code": "7500000001",
                "name": "CUADERNO PROFESIONAL",
                "unit": "PIEZA",
                "qty": 2000,
                "list_price": 2500,
                "unit_price": 2500,
                "unit_cost": 1500,
                "discount": 0,
                "subtotal": 5000
            }]
        }),
    };

    // 3. Cancelación de la venta
    let cancel_ev = NewEvent {
        kind: "sale.cancelled".to_string(),
        payload: json!({
            "sale_id": "sale_1",
            "cancel_id": "cancel_1",
            "reason": "cliente cambio de opinion",
            "restored_stock": true
        }),
    };

    // En dev_normal: aplicamos venta y luego cancelacion (orden cronologico)
    let evs = dev_normal
        .emit_batch(None, vec![sale_ev, cancel_ev])
        .unwrap();
    let sale_event = evs[0].clone();
    let cancel_event = evs[1].clone();

    // En dev_inverso: importamos primero cancelacion, y luego venta (orden inverso)
    dev_inverso.import(&[cancel_event]).unwrap();
    dev_inverso.import(&[sale_event]).unwrap();

    // Ambas deben reportar la venta como cancelada
    let sale_normal = get_sale(&dev_normal.conn, "sale_1").unwrap().unwrap();
    let sale_inverso = get_sale(&dev_inverso.conn, "sale_1").unwrap().unwrap();
    assert_eq!(sale_normal["status"], "cancelada");
    assert_eq!(sale_inverso["status"], "cancelada");
    assert_eq!(sale_normal["cancel_reason"], "cliente cambio de opinion");
    assert_eq!(sale_inverso["cancel_reason"], "cliente cambio de opinion");

    // El stock debe haber regresado a 10 piezas (10,000 milli) en ambos
    let stock_norm: i64 = dev_normal
        .conn
        .query_row(
            "SELECT SUM(delta_milli) FROM stock_moves WHERE product_id = 'prod_1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let stock_inv: i64 = dev_inverso
        .conn
        .query_row(
            "SELECT SUM(delta_milli) FROM stock_moves WHERE product_id = 'prod_1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(stock_norm, 10000);
    assert_eq!(stock_inv, 10000);

    // Las huellas de estado deben coincidir exactamente
    assert_eq!(
        dev_normal.state_hash().unwrap(),
        dev_inverso.state_hash().unwrap()
    );
}

#[test]
fn cierre_de_caja_antes_de_abrirla_da_mismo_estado_y_queda_cerrada() {
    // // R37: Cierre conmutativo sin UPDATE sobre cash_sessions.
    let mut dev_normal = Store::open_memory("Caja-Norm").unwrap();
    let mut dev_inverso = Store::open_memory("Caja-Inv").unwrap();

    let open_ev = NewEvent {
        kind: "cash.opened".to_string(),
        payload: json!({
            "session_id": "sess_1",
            "opened_at": 1000,
            "initial_cents": 50000,
            "note": "Turno matutino"
        }),
    };
    let close_ev = NewEvent {
        kind: "cash.closed".to_string(),
        payload: json!({
            "session_id": "sess_1",
            "closed_by": "admin",
            "closed_at": 5000,
            "declared_cents": 52000,
            "expected_cents": 52000,
            "difference_cents": 0,
            "note": "Cuadre exacto"
        }),
    };

    let evs = dev_normal
        .emit_batch(None, vec![open_ev, close_ev])
        .unwrap();
    let open_event = evs[0].clone();
    let close_event = evs[1].clone();

    // En dev_inverso: recibimos close antes que open
    dev_inverso.import(&[close_event]).unwrap();
    dev_inverso.import(&[open_event]).unwrap();

    // En ambos, cash_status para el dispositivo de origen debe indicar que la caja está cerrada
    let stat_norm = cash_status(&dev_normal.conn, &dev_normal.device_id).unwrap();
    let stat_inv = cash_status(&dev_inverso.conn, &dev_normal.device_id).unwrap();
    assert_eq!(stat_norm["open"], false);
    assert_eq!(stat_inv["open"], false);
    assert_eq!(stat_norm["last"]["counted_cents"], 52000);
    assert_eq!(stat_inv["last"]["counted_cents"], 52000);

    assert_eq!(
        dev_normal.state_hash().unwrap(),
        dev_inverso.state_hash().unwrap()
    );
}

#[test]
fn edicion_de_producto_antes_de_creacion_conserva_campos_mas_recientes_por_hlc() {
    // // R13: LWW por campo usando product_fields_hlc.
    let mut dev_normal = Store::open_memory("A").unwrap();
    let mut dev_inverso = Store::open_memory("B").unwrap();

    let create_ev = NewEvent {
        kind: "product.created".to_string(),
        payload: json!({
            "product_id": "prod_cr",
            "barcode": "1111",
            "internal_code": "IC1",
            "name": "ORIGINAL",
            "search_name": "original",
            "category": "General",
            "unit": "PIEZA",
            "price_cents": 1000,
            "cost_cents": 500,
            "stock_min_milli": 1000,
            "active": true
        }),
    };

    let update_ev = NewEvent {
        kind: "product.updated".to_string(),
        payload: json!({
            "product_id": "prod_cr",
            "fields": {
                "name": "NOMBRE ACTUALIZADO",
                "price_cents": 1250
            }
        }),
    };

    // En dev_normal: creacion (HLC menor) luego actualizacion (HLC mayor)
    let ev1 = dev_normal
        .emit(create_ev.kind.as_str(), create_ev.payload)
        .unwrap();
    let ev2 = dev_normal
        .emit(update_ev.kind.as_str(), update_ev.payload)
        .unwrap();

    // En dev_inverso: recibimos update primero (con su HLC mayor), luego create
    dev_inverso.import(&[ev2]).unwrap();
    dev_inverso.import(&[ev1]).unwrap();

    let prod_norm = find_product(&dev_normal.conn, "1111").unwrap().unwrap();
    let prod_inv = find_product(&dev_inverso.conn, "1111").unwrap().unwrap();

    assert_eq!(prod_norm["name"], "NOMBRE ACTUALIZADO");
    assert_eq!(prod_inv["name"], "NOMBRE ACTUALIZADO");
    assert_eq!(prod_norm["price_cents"], 1250);
    assert_eq!(prod_inv["price_cents"], 1250);
    assert_eq!(prod_norm["cost_cents"], 500);
    assert_eq!(prod_inv["cost_cents"], 500);

    assert_eq!(
        dev_normal.state_hash().unwrap(),
        dev_inverso.state_hash().unwrap()
    );
}
