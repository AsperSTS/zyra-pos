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
        "stock.received" => renombrar(&mut mapa, "delta_milli", "qty_milli"),
        "cash.moved" => renombrar(&mut mapa, "id", "move_id"),
        "expense.recorded" => {
            renombrar(&mut mapa, "id", "expense_id");
            renombrar(&mut mapa, "note", "description");
        }
        _ => {}
    }
    Value::Object(mapa)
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
    fn movimiento_de_caja_con_id_pasa_a_move_id() {
        let viejo = json!({"id": "m1", "session_id": "s1", "kind": "in", "amount_cents": 500, "reason": "x"});
        let nuevo = upcast("cash.moved", 2, viejo);
        assert_eq!(nuevo["move_id"], "m1");
        assert!(nuevo.get("id").is_none());
    }
}
