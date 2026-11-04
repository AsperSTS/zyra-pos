//! Actualizador de esquemas de eventos (upcaster).
//!
//! Convierte cargas útiles antiguas al esquema actual de forma transparente.
//! Para v2, la transformación es la función identidad (D1: sin datos v1 que conservar).

use serde_json::Value;

/// Actualiza un payload de una versión anterior a la versión actual del esquema.
pub fn upcast(_kind: &str, _schema_ver: i32, payload: Value) -> Value {
    // Para v2 actúa como función identidad.
    payload
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn upcast_identidad_para_version_2() {
        let val = json!({"hello": "world"});
        let result = upcast("sale.completed", 2, val.clone());
        assert_eq!(result, val);
    }
}
