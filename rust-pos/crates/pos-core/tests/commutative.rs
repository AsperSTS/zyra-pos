//! Pruebas de conmutatividad y convergencia ante desorden de entrega (B1, B2, B18).

use serde_json::json;

use pos_core::events::NewEvent;
use pos_core::queries::expenses::list_expenses;
use pos_core::queries::stock::list_pending_price_schedules;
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

#[test]
fn anulacion_antes_que_gasto_da_mismo_estado_que_orden_normal() {
    let mut dev_normal = Store::open_memory("Dev-Norm").unwrap();
    let mut dev_inverso = Store::open_memory("Dev-Inv").unwrap();

    let exp_id = "exp_100";
    let ev_rec = NewEvent {
        kind: "expense.recorded".to_string(),
        payload: json!({
            "expense_id": exp_id,
            "session_id": null,
            "category": "SERVICIOS",
            "amount_cents": 3500,
            "description": "Luz",
            "recipient": "CFE"
        }),
    };
    let ev_void = NewEvent {
        kind: "expense.voided".to_string(),
        payload: json!({
            "expense_id": exp_id,
            "reason": "duplicado",
            "voided_by": "user_admin",
            "description": "Luz",
            "amount_cents": 3500,
            "category": "SERVICIOS"
        }),
    };

    let evs = dev_normal.emit_batch(None, vec![ev_rec, ev_void]).unwrap();
    let rec = evs[0].clone();
    let void = evs[1].clone();

    // Inverso: void primero, luego recorded
    dev_inverso.import(&[void]).unwrap();
    dev_inverso.import(&[rec]).unwrap();

    let list_norm = list_expenses(&dev_normal.conn, None, None, None, 10).unwrap();
    let list_inv = list_expenses(&dev_inverso.conn, None, None, None, 10).unwrap();
    assert_eq!(list_norm.len(), 0);
    assert_eq!(list_inv.len(), 0);

    assert_eq!(
        dev_normal.state_hash().unwrap(),
        dev_inverso.state_hash().unwrap()
    );
}

#[test]
fn cancelacion_antes_que_precio_programado_da_mismo_estado() {
    let mut dev_normal = Store::open_memory("Dev-Norm").unwrap();
    let mut dev_inverso = Store::open_memory("Dev-Inv").unwrap();

    let sched_id = "sched_1";
    let prod_id = "prod_sched";

    let ev_prod = NewEvent {
        kind: "product.created".to_string(),
        payload: json!({
            "product_id": prod_id,
            "barcode": "9999",
            "name": "TEST SCHED",
            "search_name": "test sched",
            "category": "Gen",
            "unit": "PIEZA",
            "price_cents": 1000,
            "active": true
        }),
    };
    let init_evs = dev_normal.emit_batch(None, vec![ev_prod]).unwrap();
    dev_inverso.import(&init_evs).unwrap();

    let ev_sched = NewEvent {
        kind: "price.scheduled".to_string(),
        payload: json!({
            "schedule_id": sched_id,
            "product_id": prod_id,
            "scheduled_price_cents": 1500,
            "effective_at": 2000,
            "threshold_stock_milli": 1000,
            "apply_mode": "NEW_ONLY",
            "reason": "sube"
        }),
    };
    let ev_canc = NewEvent {
        kind: "price.schedule_cancelled".to_string(),
        payload: json!({
            "schedule_id": sched_id,
            "product_id": prod_id,
            "reason": "cancelado por dueno"
        }),
    };

    let evs = dev_normal
        .emit_batch(None, vec![ev_sched, ev_canc])
        .unwrap();
    let sched_ev = evs[0].clone();
    let canc_ev = evs[1].clone();

    // Inverso: cancel primero, luego sched
    dev_inverso.import(&[canc_ev]).unwrap();
    dev_inverso.import(&[sched_ev]).unwrap();

    let pending_norm = list_pending_price_schedules(&dev_normal.conn).unwrap();
    let pending_inv = list_pending_price_schedules(&dev_inverso.conn).unwrap();
    assert_eq!(pending_norm.len(), 0);
    assert_eq!(pending_inv.len(), 0);

    assert_eq!(
        dev_normal.state_hash().unwrap(),
        dev_inverso.state_hash().unwrap()
    );
}

#[test]
fn remocion_de_codigo_antes_que_alta_da_mismo_estado() {
    let mut dev_normal = Store::open_memory("Dev-Norm").unwrap();
    let mut dev_inverso = Store::open_memory("Dev-Inv").unwrap();

    let prod_id = "prod_barc";
    let init_evs = dev_normal
        .emit_batch(
            None,
            vec![NewEvent {
                kind: "product.created".to_string(),
                payload: json!({
                    "product_id": prod_id,
                    "barcode": "BASE1",
                    "name": "TEST BARC",
                    "search_name": "test barc",
                    "category": "Gen",
                    "unit": "PIEZA",
                    "price_cents": 1000,
                    "active": true
                }),
            }],
        )
        .unwrap();
    dev_inverso.import(&init_evs).unwrap();

    let ev_add = NewEvent {
        kind: "product.barcode_added".to_string(),
        payload: json!({
            "product_id": prod_id,
            "barcode": "ALT123",
            "label": "Secundario"
        }),
    };
    let ev_rem = NewEvent {
        kind: "product.barcode_removed".to_string(),
        payload: json!({
            "product_id": prod_id,
            "barcode": "ALT123"
        }),
    };

    let evs = dev_normal.emit_batch(None, vec![ev_add, ev_rem]).unwrap();
    let add_ev = evs[0].clone();
    let rem_ev = evs[1].clone();

    dev_inverso.import(&[rem_ev]).unwrap();
    dev_inverso.import(&[add_ev]).unwrap();

    let found_norm = find_product(&dev_normal.conn, "ALT123").unwrap();
    let found_inv = find_product(&dev_inverso.conn, "ALT123").unwrap();
    assert!(found_norm.is_none());
    assert!(found_inv.is_none());

    assert_eq!(
        dev_normal.state_hash().unwrap(),
        dev_inverso.state_hash().unwrap()
    );
}

#[test]
fn resolucion_de_conflicto_antes_que_alta_da_mismo_estado() {
    let mut dev_normal = Store::open_memory("Dev-Norm").unwrap();
    let mut dev_inverso = Store::open_memory("Dev-Inv").unwrap();

    let p1 = "prod_c1";
    let p2 = "prod_c2";
    let init_evs = dev_normal
        .emit_batch(
            None,
            vec![
                NewEvent {
                    kind: "product.created".to_string(),
                    payload: json!({
                        "product_id": p1,
                        "barcode": "SHARED_CODE",
                        "name": "PROD 1",
                        "search_name": "prod 1",
                        "category": "Cat 1",
                        "unit": "PIEZA",
                        "price_cents": 1000,
                        "active": true
                    }),
                },
                NewEvent {
                    kind: "product.created".to_string(),
                    payload: json!({
                        "product_id": p2,
                        "barcode": "OTHER_BASE",
                        "name": "PROD 2",
                        "search_name": "prod 2",
                        "category": "Cat 2",
                        "unit": "PIEZA",
                        "price_cents": 2000,
                        "active": true
                    }),
                },
            ],
        )
        .unwrap();
    dev_inverso.import(&init_evs).unwrap();

    let ev_add = NewEvent {
        kind: "product.barcode_added".to_string(),
        payload: json!({
            "product_id": p2,
            "barcode": "SHARED_CODE",
            "label": "conflicto"
        }),
    };
    let ev_res = NewEvent {
        kind: "code_conflict.resolved".to_string(),
        payload: json!({
            "conflict_id": "conf_1",
            "barcode": "SHARED_CODE",
            "chosen_product_id": p1,
            "resolved_by": "admin"
        }),
    };

    let evs = dev_normal.emit_batch(None, vec![ev_add, ev_res]).unwrap();
    let add_ev = evs[0].clone();
    let res_ev = evs[1].clone();

    dev_inverso.import(&[res_ev]).unwrap();
    dev_inverso.import(&[add_ev]).unwrap();

    assert_eq!(
        dev_normal.state_hash().unwrap(),
        dev_inverso.state_hash().unwrap()
    );
}

#[test]
fn cambios_de_pin_antes_que_creacion_de_usuario_conservan_pin_y_nombre() {
    let mut dev_normal = Store::open_memory("Dev-Norm").unwrap();
    let mut dev_inverso = Store::open_memory("Dev-Inv").unwrap();

    let u1 = "user_u1";
    let u2 = "user_u2";

    let ev_create = NewEvent {
        kind: "user.created".to_string(),
        payload: json!({
            "user_id": u1,
            "name": "Juan Perez",
            "username": "juan",
            "role": "cajero",
            "pin_hash": "hash_inicial",
            "active": true,
            "created_at": 1000
        }),
    };
    let ev_pin1 = NewEvent {
        kind: "user.pin_changed".to_string(),
        payload: json!({
            "user_id": u1,
            "pin_hash": "hash_pin_1"
        }),
    };
    let ev_pin2 = NewEvent {
        kind: "user.pin_changed".to_string(),
        payload: json!({
            "user_id": u1,
            "pin_hash": "hash_pin_2"
        }),
    };

    let ev_create2 = NewEvent {
        kind: "user.created".to_string(),
        payload: json!({
            "user_id": u2,
            "name": "Ana Gomez",
            "username": "ana",
            "role": "cajero",
            "pin_hash": "hash_ana_init",
            "active": true,
            "created_at": 1000
        }),
    };
    let ev_pin2_ana = NewEvent {
        kind: "user.pin_changed".to_string(),
        payload: json!({
            "user_id": u2,
            "pin_hash": "hash_ana_pin"
        }),
    };

    let evs = dev_normal
        .emit_batch(
            None,
            vec![ev_create, ev_pin1, ev_pin2, ev_create2, ev_pin2_ana],
        )
        .unwrap();

    let create_u1 = evs[0].clone();
    let pin1_u1 = evs[1].clone();
    let pin2_u1 = evs[2].clone();
    let create_u2 = evs[3].clone();
    let pin_u2 = evs[4].clone();

    dev_inverso.import(&[pin1_u1]).unwrap();
    dev_inverso.import(&[pin_u2]).unwrap();
    dev_inverso.import(&[pin2_u1]).unwrap();
    dev_inverso.import(&[create_u1]).unwrap();
    dev_inverso.import(&[create_u2]).unwrap();

    let (u1_name, u1_uname, u1_pin): (String, String, String) = dev_inverso
        .conn
        .query_row(
            "SELECT name, username, pin_hash FROM users WHERE id = ?1",
            [u1],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(u1_name, "Juan Perez");
    assert_eq!(u1_uname, "juan");
    assert_eq!(u1_pin, "hash_pin_2");

    assert_eq!(
        dev_normal.state_hash().unwrap(),
        dev_inverso.state_hash().unwrap()
    );
}

#[test]
fn cierre_de_sesion_antes_que_inicio_da_mismo_estado() {
    let mut dev_normal = Store::open_memory("Dev-Norm").unwrap();
    let mut dev_inverso = Store::open_memory("Dev-Inv").unwrap();

    let sess_id = "sess_audit_1";
    let ev_start = NewEvent {
        kind: "auth.session_started".to_string(),
        payload: json!({
            "session_id": sess_id,
            "user_id": "u1",
            "device_id": "dev1",
            "started_at": 1000,
            "method": "pin"
        }),
    };
    let ev_end = NewEvent {
        kind: "session.ended".to_string(),
        payload: json!({
            "session_id": sess_id,
            "ended_at": 5000
        }),
    };

    let evs = dev_normal.emit_batch(None, vec![ev_start, ev_end]).unwrap();
    let start_ev = evs[0].clone();
    let end_ev = evs[1].clone();

    dev_inverso.import(&[end_ev]).unwrap();
    dev_inverso.import(&[start_ev]).unwrap();

    let ended_norm: Option<i64> = dev_normal
        .conn
        .query_row(
            "SELECT ended_at FROM sessions_log WHERE session_id = ?1",
            [sess_id],
            |r| r.get(0),
        )
        .unwrap();
    let ended_inv: Option<i64> = dev_inverso
        .conn
        .query_row(
            "SELECT ended_at FROM sessions_log WHERE session_id = ?1",
            [sess_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(ended_norm, Some(5000));
    assert_eq!(ended_inv, Some(5000));

    assert_eq!(
        dev_normal.state_hash().unwrap(),
        dev_inverso.state_hash().unwrap()
    );
}

#[test]
fn actualizacion_de_ajustes_desordenada_respeta_hlc() {
    let mut dev_normal = Store::open_memory("Dev-Norm").unwrap();
    let mut dev_inverso = Store::open_memory("Dev-Inv").unwrap();

    let ev_set1 = NewEvent {
        kind: "settings.updated".to_string(),
        payload: json!({
            "key": "business_name",
            "value": "TIENDA INICIAL"
        }),
    };
    let ev_set2 = NewEvent {
        kind: "settings.updated".to_string(),
        payload: json!({
            "key": "business_name",
            "value": "TIENDA ACTUALIZADA"
        }),
    };

    let evs = dev_normal.emit_batch(None, vec![ev_set1, ev_set2]).unwrap();
    let set1 = evs[0].clone();
    let set2 = evs[1].clone();

    dev_inverso.import(&[set2]).unwrap();
    dev_inverso.import(&[set1]).unwrap();

    let val_norm: String = dev_normal
        .conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'business_name'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let val_inv: String = dev_inverso
        .conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'business_name'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(val_norm, "TIENDA ACTUALIZADA");
    assert_eq!(val_inv, "TIENDA ACTUALIZADA");

    assert_eq!(
        dev_normal.state_hash().unwrap(),
        dev_inverso.state_hash().unwrap()
    );
}

#[test]
fn evento_con_prev_hash_alterado_va_a_cuarentena() {
    let mut dev1 = Store::open_memory("Dev1").unwrap();
    let mut dev2 = Store::open_memory("Dev2").unwrap();

    let ev1 = NewEvent {
        kind: "settings.updated".to_string(),
        payload: json!({"key": "k1", "value": "v1"}),
    };
    let ev2 = NewEvent {
        kind: "settings.updated".to_string(),
        payload: json!({"key": "k2", "value": "v2"}),
    };

    let evs = dev1.emit_batch(None, vec![ev1, ev2]).unwrap();
    let event1 = evs[0].clone();
    let mut event2_corrupt = evs[1].clone();

    event2_corrupt.prev_hash = "hash_falso_invalido".to_string();
    let payload_str = serde_json::to_string(&event2_corrupt.payload).unwrap();
    event2_corrupt.hash = pos_core::store::hash_event(
        &event2_corrupt.prev_hash,
        &event2_corrupt.device_id,
        event2_corrupt.seq,
        &event2_corrupt.kind,
        &payload_str,
    );

    dev2.import(&[event1]).unwrap();

    let rep = dev2.import_report(&[event2_corrupt.clone()]).unwrap();
    assert_eq!(rep.applied, 0);
    assert_eq!(rep.quarantined, 1);

    let (reason, status): (String, String) = dev2
        .conn
        .query_row(
            "SELECT reason, status FROM quarantine WHERE quarantine_id = ?1",
            [&event2_corrupt.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(reason, "hash_chain_broken");
    assert_eq!(status, "quarantined");
}
