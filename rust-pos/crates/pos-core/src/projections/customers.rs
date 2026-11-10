//! Proyección del catálogo de clientes.

use rusqlite::{params, Connection};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::model::Event;

pub fn apply_customer_upsert(conn: &Connection, event: &Event) -> Result<()> {
    let p = &event.payload;
    // Dos formas del evento: datos dentro de `customer`, o planos (eventos viejos).
    let (c, id) = match p.get("customer") {
        Some(c) => (
            c,
            c.get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| Error::msg("falta customer.id"))?,
        ),
        None => (
            p,
            p.get("customer_id")
                .or_else(|| p.get("id"))
                .and_then(Value::as_str)
                .ok_or_else(|| Error::msg("falta customer_id"))?,
        ),
    };
    let text = |key: &str| c.get(key).and_then(Value::as_str);
    let name = text("name").unwrap_or("");
    let phone = text("phone").unwrap_or("");
    let note = text("note").unwrap_or("");
    let limit = c
        .get("credit_limit_cents")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let has_credit = c
        .get("has_credit")
        .and_then(Value::as_bool)
        .unwrap_or(false) as i64;
    let (tax_id, tax_name, tax_zip, tax_regime) = (
        text("tax_id"),
        text("tax_name"),
        text("tax_zip"),
        text("tax_regime"),
    );

    conn.execute(
        "INSERT INTO customers
            (id, name, phone, credit_limit_cents, has_credit, tax_id, tax_name, tax_zip, tax_regime, note, updated_hlc)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT(id) DO UPDATE SET
            name = excluded.name,
            phone = excluded.phone,
            credit_limit_cents = excluded.credit_limit_cents,
            has_credit = excluded.has_credit,
            tax_id = excluded.tax_id,
            tax_name = excluded.tax_name,
            tax_zip = excluded.tax_zip,
            tax_regime = excluded.tax_regime,
            note = excluded.note,
            updated_hlc = excluded.updated_hlc
         WHERE excluded.updated_hlc > customers.updated_hlc",
        params![id, name, phone, limit, has_credit, tax_id, tax_name, tax_zip, tax_regime, note, event.hlc],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use serde_json::json;

    fn evento(payload: Value, hlc: &str) -> Event {
        Event {
            id: format!("e-{hlc}"),
            device_id: "d".into(),
            store_id: String::new(),
            seq: 1,
            hlc: hlc.into(),
            kind: "customer.upserted".into(),
            schema_ver: 2,
            actor_id: String::new(),
            payload,
            prev_hash: String::new(),
            hash: String::new(),
            created_at: 0,
        }
    }

    fn fila(conn: &Connection, id: &str) -> (String, String, i64, Option<String>) {
        conn.query_row(
            "SELECT name, phone, credit_limit_cents, tax_id FROM customers WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap()
    }

    #[test]
    fn acepta_la_forma_anidada_y_la_plana_de_eventos_viejos() {
        let store = Store::open_memory("Caja").unwrap();
        let anidada = json!({"customer": {"id": "C1", "name": "Ana", "phone": "555", "credit_limit_cents": 1000, "tax_id": "XAXX010101000"}});
        apply_customer_upsert(&store.conn, &evento(anidada, "0001")).unwrap();
        assert_eq!(
            fila(&store.conn, "C1"),
            (
                "Ana".into(),
                "555".into(),
                1000,
                Some("XAXX010101000".into())
            )
        );

        let plana = json!({"customer_id": "C2", "name": "Beto"});
        apply_customer_upsert(&store.conn, &evento(plana, "0002")).unwrap();
        assert_eq!(
            fila(&store.conn, "C2"),
            ("Beto".into(), String::new(), 0, None)
        );

        let plana_con_id = json!({"id": "C3", "name": "Cata"});
        apply_customer_upsert(&store.conn, &evento(plana_con_id, "0003")).unwrap();
        assert_eq!(fila(&store.conn, "C3").0, "Cata");
    }

    #[test]
    fn sin_id_falla_con_el_mensaje_de_cada_forma() {
        let store = Store::open_memory("Caja").unwrap();
        let e1 = apply_customer_upsert(
            &store.conn,
            &evento(json!({"customer": {"name": "x"}}), "1"),
        )
        .unwrap_err();
        assert!(e1.to_string().contains("falta customer.id"));
        let e2 =
            apply_customer_upsert(&store.conn, &evento(json!({"name": "x"}), "2")).unwrap_err();
        assert!(e2.to_string().contains("falta customer_id"));
    }

    #[test]
    fn gana_el_evento_con_hlc_mayor_sin_importar_el_orden_de_llegada() {
        let store = Store::open_memory("Caja").unwrap();
        let nuevo = evento(json!({"customer": {"id": "C1", "name": "Nuevo"}}), "0009");
        let viejo = evento(json!({"customer": {"id": "C1", "name": "Viejo"}}), "0002");
        apply_customer_upsert(&store.conn, &nuevo).unwrap();
        apply_customer_upsert(&store.conn, &viejo).unwrap();
        assert_eq!(fila(&store.conn, "C1").0, "Nuevo");
    }
}
