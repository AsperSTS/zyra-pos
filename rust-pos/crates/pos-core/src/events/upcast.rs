//! Actualizador de esquemas de eventos (upcaster).
//!
//! Lleva cargas útiles con nombres de campo antiguos o alternos a la forma canónica del struct tipado
//! (`events/payloads.rs`). Se aplica al leer: en las proyecciones y al reconstruir. Los eventos guardados
//! NUNCA se reescriben: la cadena de hashes no se toca.
//!
//! Regla de migración (docs/MIGRACION_CONTRATO_EVENTOS.md, paso 2): para cada kind con más de una forma de
//! emisión, la forma canónica es la que lee la proyección. Una prueba demuestra que el estado proyectado
//! es idéntico con la forma antigua y con la canónica.

use serde_json::{Map, Value};

/// Actualiza un payload de una versión anterior a la forma canónica del kind.
pub fn upcast(kind: &str, _schema_ver: i32, payload: Value) -> Value {
    let Value::Object(mut mapa) = payload else {
        return payload;
    };
    match kind {
        "stock.received" => {
            renombrar(&mut mapa, "delta_milli", "qty_milli");
            por_defecto(&mut mapa, "reason", Value::from("recepcion"));
        }
        "stock.counted" => {
            por_defecto(&mut mapa, "reason", Value::from("conteo"));
            por_defecto(&mut mapa, "note", Value::from(""));
        }
        "code_conflict.resolved" => {
            renombrar(&mut mapa, "winning_product_id", "chosen_product_id");
            por_defecto(&mut mapa, "conflict_id", Value::from(""));
            por_defecto(&mut mapa, "resolved_by", Value::from(""));
        }
        "cash.moved" => renombrar(&mut mapa, "id", "move_id"),
        "expense.recorded" => {
            renombrar(&mut mapa, "id", "expense_id");
            renombrar(&mut mapa, "note", "description");
        }
        "sale.completed" if !mapa.contains_key("sale") && mapa.contains_key("sale_id") => {
            let cabecera = cabecera_de_venta_plana(&mapa);
            mapa.insert("sale".to_string(), Value::Object(cabecera));
        }
        "cash.opened" => {
            // Forma anterior: objeto anidado `session`.
            if let Some(Value::Object(s)) = mapa.remove("session") {
                mapa.insert(
                    "session_id".into(),
                    s.get("id").cloned().unwrap_or(Value::Null),
                );
                mapa.insert(
                    "initial_cents".into(),
                    s.get("opening_cents").cloned().unwrap_or(Value::from(0)),
                );
                if let Some(v) = s.get("opened_at") {
                    mapa.insert("opened_at".into(), v.clone());
                }
                if let Some(v) = s.get("note") {
                    mapa.insert("note".into(), v.clone());
                }
            }
            por_defecto(&mut mapa, "cashier_id", Value::from(""));
            por_defecto(&mut mapa, "note", Value::from(""));
        }
        "cash.closed" => {
            renombrar(&mut mapa, "counted_cents", "declared_cents");
            mapa.remove("uncounted");
            por_defecto(&mut mapa, "note", Value::from(""));
            mapa.entry("declared_cents").or_insert(Value::Null);
        }
        "credit.opened" => {
            // Eventos viejos omitían campos; se completan con los mismos valores
            // que la proyección usaba por omisión, así el estado no cambia.
            por_defecto(&mut mapa, "term_type", Value::from("flexible"));
            por_defecto(&mut mapa, "down_payment_cents", Value::from(0));
            por_defecto(&mut mapa, "installments_count", Value::from(1));
            por_defecto(&mut mapa, "frequency", Value::from("quincenal"));
            por_defecto(&mut mapa, "item_description", Value::from(""));
            por_defecto(&mut mapa, "notes", Value::from(""));
            por_defecto(&mut mapa, "installments", Value::Array(Vec::new()));
            mapa.entry("sale_id").or_insert(Value::Null);
        }
        "credit.payment" => {
            por_defecto(&mut mapa, "method", Value::from("efectivo"));
            por_defecto(&mut mapa, "note", Value::from(""));
            mapa.entry("cash_session_id").or_insert(Value::Null);
        }
        "auth.session_started" => por_defecto(&mut mapa, "method", Value::from("pin")),
        "customer.upsert" | "customer.upserted" => {
            if let Some(Value::Object(c)) = mapa.remove("customer") {
                for (k, v) in c {
                    if k == "id" {
                        mapa.insert("customer_id".into(), v);
                    } else {
                        mapa.insert(k, v);
                    }
                }
            }
            renombrar(&mut mapa, "id", "customer_id");
            por_defecto(&mut mapa, "credit_limit_cents", Value::from(0));
            por_defecto(&mut mapa, "has_credit", Value::from(false));
        }
        _ => {}
    }
    Value::Object(mapa)
}

/// Pone `valor` si el campo falta o es `null`.
fn por_defecto(mapa: &mut Map<String, Value>, clave: &str, valor: Value) {
    if mapa.get(clave).is_none_or(Value::is_null) {
        mapa.insert(clave.to_string(), valor);
    }
}

/// Forma plana de `sale.completed` (struct tipado) → objeto `sale` que lee la proyección.
/// Equivale campo por campo a lo que la proyección hace con la forma plana.
fn cabecera_de_venta_plana(p: &Map<String, Value>) -> Map<String, Value> {
    let total = p.get("total").and_then(Value::as_i64).unwrap_or(0);
    let descuento = p.get("discount").and_then(Value::as_i64).unwrap_or(0);
    let mut s = Map::new();
    s.insert(
        "id".into(),
        p.get("sale_id").cloned().unwrap_or(Value::Null),
    );
    s.insert(
        "folio".into(),
        p.get("folio").cloned().unwrap_or(Value::Null),
    );
    s.insert(
        "sale_number".into(),
        p.get("sale_number").cloned().unwrap_or(Value::Null),
    );
    s.insert(
        "cash_session_id".into(),
        p.get("cash_session_id").cloned().unwrap_or(Value::Null),
    );
    s.insert(
        "customer_id".into(),
        p.get("customer_id").cloned().unwrap_or(Value::Null),
    );
    s.insert(
        "order_id".into(),
        p.get("order_id").cloned().unwrap_or(Value::Null),
    );
    s.insert("subtotal_cents".into(), Value::from(total + descuento));
    s.insert("discount_cents".into(), Value::from(descuento));
    s.insert("total_cents".into(), Value::from(total));
    s.insert(
        "paid_cents".into(),
        p.get("cash_received")
            .cloned()
            .unwrap_or_else(|| Value::from(total)),
    );
    s.insert(
        "change_cents".into(),
        Value::from(p.get("change").and_then(Value::as_i64).unwrap_or(0)),
    );
    s.insert("payment_method".into(), Value::from("efectivo"));
    s.insert("note".into(), p.get("note").cloned().unwrap_or(Value::Null));
    s
}

/// Pasa `viejo` a `nuevo` si el nuevo no existe. Nunca sobrescribe un campo canónico.
fn renombrar(mapa: &mut Map<String, Value>, viejo: &str, nuevo: &str) {
    if !mapa.contains_key(nuevo) {
        if let Some(valor) = mapa.remove(viejo) {
            mapa.insert(nuevo.to_string(), valor);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn upcast_identidad_para_kinds_sin_formas_alternas() {
        let val = json!({"hello": "world"});
        assert_eq!(upcast("sale.completed", 2, val.clone()), val);
    }

    #[test]
    fn stock_recibido_con_delta_pasa_a_qty_milli() {
        let viejo =
            json!({"product_id": "p1", "delta_milli": 5000, "reason": "inicial", "note": "x"});
        let nuevo = upcast("stock.received", 2, viejo);
        assert_eq!(nuevo["qty_milli"], 5000);
        assert!(nuevo.get("delta_milli").is_none());
    }

    #[test]
    fn stock_recibido_canonico_no_cambia() {
        let canonico = json!({"product_id": "p1", "qty_milli": 5000, "reason": "compra"});
        assert_eq!(upcast("stock.received", 2, canonico.clone()), canonico);
    }

    #[test]
    fn gasto_con_id_y_note_pasa_a_expense_id_y_description() {
        let viejo = json!({"id": "g1", "category": "LUZ", "amount_cents": 900, "note": "recibo"});
        let nuevo = upcast("expense.recorded", 2, viejo);
        assert_eq!(nuevo["expense_id"], "g1");
        assert_eq!(nuevo["description"], "recibo");
        assert!(nuevo.get("id").is_none() && nuevo.get("note").is_none());
    }

    #[test]
    fn venta_plana_pasa_a_objeto_sale() {
        let plana = json!({"sale_id": "v1", "folio": "F-1", "sale_number": 7, "total": 1000, "discount": 100, "cash_received": 1500, "change": 500, "items": []});
        let nuevo = upcast("sale.completed", 2, plana);
        assert_eq!(nuevo["sale"]["id"], "v1");
        assert_eq!(nuevo["sale"]["total_cents"], 1000);
        assert_eq!(nuevo["sale"]["subtotal_cents"], 1100);
        assert_eq!(nuevo["sale"]["paid_cents"], 1500);
    }

    #[test]
    fn venta_en_forma_de_objeto_no_cambia() {
        let canonico = json!({"sale": {"id": "v1", "total_cents": 1000}, "items": []});
        assert_eq!(upcast("sale.completed", 2, canonico.clone()), canonico);
    }

    #[test]
    fn movimiento_de_caja_con_id_pasa_a_move_id() {
        let viejo = json!({"id": "m1", "session_id": "s1", "kind": "in", "amount_cents": 500, "reason": "x"});
        let nuevo = upcast("cash.moved", 2, viejo);
        assert_eq!(nuevo["move_id"], "m1");
        assert!(nuevo.get("id").is_none());
    }
}
