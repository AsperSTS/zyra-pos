//! Paso 2 de AUD4: una carga con la forma antigua y la canónica deben dejar EXACTAMENTE el mismo estado
//! proyectado. Los eventos guardados no se reescriben; el upcaster los lleva a la forma canónica al proyectar.

use pos_core::model::Event;
use pos_core::projections::{self, PROJECTION_TABLES};
use pos_core::Store;
use serde_json::{json, Value};

fn evento(kind: &str, payload: Value) -> Event {
    Event {
        id: "11111111-1111-7111-8111-111111111111".into(),
        device_id: "dev".into(),
        store_id: "tienda".into(),
        seq: 1,
        hlc: "0000001000000:000000:dev".into(),
        kind: kind.into(),
        schema_ver: 2,
        actor_id: "usr-owner".into(),
        payload,
        prev_hash: String::new(),
        hash: String::new(),
        created_at: 1_000,
    }
}

/// Estado de todas las tablas proyectadas tras aplicar UN evento a una base limpia.
fn estado_tras(event: &Event) -> Vec<(String, Vec<String>)> {
    let store = Store::open_memory("equiv").unwrap();
    projections::apply(&store.conn, event).unwrap();
    let mut out = Vec::new();
    for tabla in PROJECTION_TABLES {
        let mut st = store
            .conn
            .prepare(&format!("SELECT * FROM {tabla}"))
            .unwrap();
        let cols = st.column_count();
        let filas: Vec<String> = st
            .query_map([], |r| {
                let mut celdas = Vec::new();
                for i in 0..cols {
                    celdas.push(format!("{:?}", r.get_ref(i)?));
                }
                Ok(celdas.join("|"))
            })
            .unwrap()
            .map(|f| f.unwrap())
            .collect();
        out.push(((*tabla).to_string(), filas));
    }
    out
}

fn assert_equivalentes(kind: &str, antiguo: Value, canonico: Value) {
    let a = estado_tras(&evento(kind, antiguo));
    let b = estado_tras(&evento(kind, canonico));
    assert_eq!(
        a, b,
        "{kind}: la forma antigua y la canónica dejan estados distintos"
    );
}

#[test]
fn stock_recibido_forma_antigua_y_canonica_son_equivalentes() {
    // Nota: la proyección exige que el producto exista; aquí solo se compara la fila de movimiento.
    assert_equivalentes(
        "stock.received",
        json!({"product_id": "p1", "delta_milli": 5000, "reason": "inicial", "note": "Stock inicial"}),
        json!({"product_id": "p1", "qty_milli": 5000, "reason": "inicial", "note": "Stock inicial"}),
    );
}

#[test]
fn movimiento_de_caja_forma_antigua_y_canonica_son_equivalentes() {
    assert_equivalentes(
        "cash.moved",
        json!({"id": "m1", "session_id": "s1", "kind": "in", "amount_cents": 500, "reason": "Cambio"}),
        json!({"move_id": "m1", "session_id": "s1", "kind": "in", "amount_cents": 500, "reason": "Cambio"}),
    );
}

#[test]
fn gasto_forma_antigua_y_canonica_son_equivalentes() {
    assert_equivalentes(
        "expense.recorded",
        json!({"id": "g1", "category": "LUZ", "amount_cents": 900, "note": "recibo"}),
        json!({"expense_id": "g1", "category": "LUZ", "amount_cents": 900, "description": "recibo"}),
    );
}

#[test]
fn venta_forma_plana_y_objeto_sale_dejan_el_mismo_estado() {
    // Forma plana (struct tipado) y forma de objeto `sale` (la que emite ops) con la misma venta.
    assert_equivalentes(
        "sale.completed",
        json!({
            "sale_id": "v1", "folio": "F-1", "sale_number": 7, "cash_session_id": null,
            "customer_id": null, "order_id": null, "total": 1000, "discount": 100,
            "cash_received": 1500, "change": 500, "note": "",
            "items": [{"id": "i1", "product_id": null, "qty_milli": 1000, "unit_price_cents": 1000,
                       "list_price": 1100, "discount": 100, "subtotal": 1000, "unit_cost_cents": null}],
            "payments": []
        }),
        json!({
            "sale": {"id": "v1", "folio": "F-1", "sale_number": 7, "cash_session_id": null,
                     "customer_id": null, "order_id": null, "subtotal_cents": 1100, "discount_cents": 100,
                     "total_cents": 1000, "paid_cents": 1500, "change_cents": 500,
                     "payment_method": "efectivo", "note": ""},
            "items": [{"id": "i1", "product_id": null, "qty_milli": 1000, "unit_price_cents": 1000,
                       "list_price": 1100, "discount": 100, "subtotal": 1000, "unit_cost_cents": null}],
            "payments": []
        }),
    );
}
