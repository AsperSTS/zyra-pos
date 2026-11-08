//! Pruebas del módulo.

use super::*;
use crate::clock::FixedClock;
use serde_json::json;

#[test]
fn emit_batch_aplica_multiples_eventos_en_orden() {
    // R66: tienda y actor quedan registrados
    let clock = Arc::new(FixedClock::new(1700000000000));
    let mut store = Store::open_memory_with_clock("Caja 1", clock).unwrap();

    let events = vec![
        NewEvent::new(
            "customer.upsert",
            json!({"customer": {"id": "c1", "name": "Juan"}}),
        ),
        NewEvent::new(
            "customer.upsert",
            json!({"customer": {"id": "c2", "name": "Pedro"}}),
        ),
    ];

    let emitted = store.emit_batch(Some("usr_admin"), events).unwrap();
    assert_eq!(emitted.len(), 2);
    assert_eq!(store.event_count().unwrap(), 2);
    assert_eq!(emitted[0].actor_id, "usr_admin");
    assert_eq!(emitted[1].actor_id, "usr_admin");
    assert_eq!(emitted[0].store_id, store.store_id);
}

#[test]
fn falla_en_segundo_evento_de_batch_no_guarda_ningun_evento() {
    // B3, B13: atomicidad completa del lote
    let clock = Arc::new(FixedClock::new(1700000000000));
    let mut store = Store::open_memory_with_clock("Caja 2", clock).unwrap();

    assert_eq!(store.event_count().unwrap(), 0);

    let events = vec![
        NewEvent::new(
            "customer.upsert",
            json!({"customer": {"id": "c1", "name": "Juan"}}),
        ),
        // El segundo evento falla porque la proyección de stock.received exige product_id
        NewEvent::new("stock.received", json!({"delta_milli": 1000})),
    ];

    let result = store.emit_batch(Some("usr_1"), events);
    assert!(result.is_err(), "El lote con evento inválido debe fallar");

    // Atomicidad: 0 eventos deben haber quedado persistidos
    assert_eq!(
        store.event_count().unwrap(),
        0,
        "No debe guardarse ningún evento si el lote falla"
    );
}

#[test]
fn sale_completed_asigna_folio_y_sale_number_secuenciales() {
    // R26: folio y correlativo automáticos
    let clock = Arc::new(FixedClock::new(1700000000000));
    let mut store = Store::open_memory_with_clock("Caja 3", clock).unwrap();

    let sale_payload = json!({
        "sale": {
            "id": "s1",
            "device_id": "Caja 3",
            "created_at": 1700000000000i64,
            "subtotal_cents": 1000,
            "discount_cents": 0,
            "total_cents": 1000,
            "paid_cents": 1000,
            "change_cents": 0,
            "payment_method": "efectivo",
            "customer_id": null,
            "note": ""
        },
        "items": []
    });

    let emitted = store.emit("sale.completed", sale_payload).unwrap();
    assert_eq!(emitted.payload["sale_number"], 1);
    assert_eq!(
        emitted.payload["folio"],
        format!("{}-00001", store.short_code)
    );
}

#[test]
fn evento_con_hash_alterado_es_rechazado_por_integridad() {
    // B10: verificación de integridad criptográfica
    let mut store_a = Store::open_memory("Nodo A").unwrap();
    let mut store_b = Store::open_memory("Nodo B").unwrap();

    let ev = store_a
        .emit(
            "customer.upsert",
            json!({"customer": {"id": "c1", "name": "Original"}}),
        )
        .unwrap();

    let mut tampered = ev.clone();
    tampered.hash = "deadbeef12345678deadbeef12345678deadbeef12345678deadbeef12345678".into();

    let res = store_b.import(&[tampered]);
    assert!(res.is_err(), "Evento con hash alterado debe ser rechazado");
    assert_eq!(
        store_b.event_count().unwrap(),
        0,
        "No debe aplicarse ningún evento adulterado"
    );
}

#[test]
fn conflicto_de_secuencia_con_id_distinto_se_registra_en_event_conflicts() {
    // B11: detección de bifurcaciones sin descartar en silencio
    let mut store_a = Store::open_memory("Nodo A").unwrap();
    let mut store_b = Store::open_memory("Nodo B").unwrap();

    let ev1 = store_a
        .emit(
            "customer.upsert",
            json!({"customer": {"id": "c1", "name": "Cliente 1"}}),
        )
        .unwrap();

    // Aplicamos ev1 en Nodo B
    let report1 = store_b.import_report(std::slice::from_ref(&ev1)).unwrap();
    assert_eq!(report1.applied, 1);
    assert_eq!(report1.duplicates, 0);
    assert_eq!(report1.conflicts, 0);

    // Creamos un evento conflictivo con la MISMA (device_id, seq) pero diferente id
    let conflict_payload = json!({"customer": {"id": "c1", "name": "Bifurcación"}});
    let conflict_payload_json = serde_json::to_string(&conflict_payload).unwrap();
    let conflict_hash = hash_event(
        &ev1.prev_hash,
        &ev1.device_id,
        ev1.seq,
        &ev1.kind,
        &conflict_payload_json,
    );

    let conflict_ev = Event {
        id: Uuid::now_v7().to_string(),
        device_id: ev1.device_id.clone(),
        store_id: ev1.store_id.clone(),
        seq: ev1.seq,
        hlc: ev1.hlc.clone(),
        kind: ev1.kind.clone(),
        schema_ver: ev1.schema_ver,
        actor_id: ev1.actor_id.clone(),
        payload: conflict_payload,
        prev_hash: ev1.prev_hash.clone(),
        hash: conflict_hash,
        created_at: ev1.created_at,
    };

    let report2 = store_b
        .import_report(std::slice::from_ref(&conflict_ev))
        .unwrap();
    assert_eq!(report2.applied, 0);
    assert_eq!(report2.duplicates, 0);
    assert_eq!(report2.conflicts, 1);

    // Verificamos que se haya registrado en la tabla event_conflicts
    let count: i64 = store_b
        .conn
        .query_row(
            "SELECT COUNT(*) FROM event_conflicts WHERE device_id = ?1 AND seq = ?2 AND incoming_id = ?3",
            params![conflict_ev.device_id, conflict_ev.seq, conflict_ev.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        count, 1,
        "El conflicto debe estar registrado en la tabla event_conflicts"
    );
}

#[test]
fn serializacion_canonica_produce_mismo_hash_independiente_del_orden_de_llaves() {
    // B10: serde_json sin preserve_order asegura orden de llaves estable alfabético
    let mut map_a = serde_json::Map::new();
    map_a.insert("zeta".to_string(), json!(10));
    map_a.insert("alfa".to_string(), json!("primero"));

    let mut map_b = serde_json::Map::new();
    map_b.insert("alfa".to_string(), json!("primero"));
    map_b.insert("zeta".to_string(), json!(10));

    let str_a = serde_json::to_string(&Value::Object(map_a)).unwrap();
    let str_b = serde_json::to_string(&Value::Object(map_b)).unwrap();

    assert_eq!(str_a, str_b);
    assert_eq!(
        hash_event("prev", "dev1", 1, "test.kind", &str_a),
        hash_event("prev", "dev1", 1, "test.kind", &str_b)
    );
}
