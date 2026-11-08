//! Huella del estado proyectado y reconstrucción desde el log.

use super::*;

impl Store {
    /// Huella del estado proyectado. Dos dispositivos convergen si coincide.
    pub fn state_hash(&self) -> Result<String> {
        let mut state = serde_json::Map::new();
        for &table in PROJECTION_TABLES {
            let mut rows = dump_table(&self.conn, &format!("SELECT * FROM {table}"))?;
            rows.sort_by_key(|a| a.to_string());
            state.insert(table.to_string(), Value::Array(rows));
        }
        for &table in crate::projections::COMMUTATIVE_FACT_TABLES {
            let mut rows = dump_table(&self.conn, &format!("SELECT * FROM {table}"))?;
            rows.sort_by_key(|a| a.to_string());
            state.insert(table.to_string(), Value::Array(rows));
        }
        let json = serde_json::to_string(&state)?;
        let mut hasher = Sha256::new();
        hasher.update(json.as_bytes());
        Ok(hex::encode(hasher.finalize()))
    }

    /// Borra las proyecciones y las reconstruye desde el log.
    /// Sirve para comprobar que el log basta para recuperar todo.
    pub fn rebuild(&mut self) -> Result<()> {
        let events = self.all_events()?;
        let tx = self.conn.transaction()?;
        for &table in PROJECTION_TABLES {
            if table == "quarantine" {
                continue;
            }
            tx.execute(&format!("DELETE FROM {table}"), [])?;
        }
        for &table in crate::projections::COMMUTATIVE_FACT_TABLES {
            tx.execute(&format!("DELETE FROM {table}"), [])?;
        }
        crate::db::migrations::seed_default_units(&tx)?;
        tx.execute("UPDATE events SET applied = 0", [])?;
        for event in &events {
            projections::apply(&tx, event)?;
            tx.execute(
                "UPDATE events SET applied = 1 WHERE id = ?1",
                params![event.id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

fn dump_table(conn: &Connection, sql: &str) -> Result<Vec<Value>> {
    use rusqlite::types::ValueRef;

    let mut stmt = conn.prepare(sql)?;
    let columns: Vec<String> = stmt.column_names().map(|c| c.to_string()).collect();
    let mut rows = stmt.query([])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        let mut object = serde_json::Map::new();
        for (index, name) in columns.iter().enumerate() {
            let value = match row.get_ref(index)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(v) => Value::from(v),
                ValueRef::Real(v) => Value::from(v),
                ValueRef::Text(v) => Value::from(String::from_utf8_lossy(v).to_string()),
                ValueRef::Blob(_) => Value::Null,
            };
            object.insert(name.clone(), value);
        }
        out.push(Value::Object(object));
    }
    Ok(out)
}
