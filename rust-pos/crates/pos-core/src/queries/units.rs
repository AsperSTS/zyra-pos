//! Consultas para unidades de medida (R58).

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnitInfo {
    pub id: String,
    pub name: String,
    pub symbol: String,
    pub allow_fractional: bool,
}

pub fn list_units(conn: &Connection) -> Result<Vec<UnitInfo>> {
    let mut stmt =
        conn.prepare("SELECT id, name, symbol, allow_fractional FROM units ORDER BY id ASC")?;
    let rows = stmt.query_map([], |row| {
        let allow: i64 = row.get(3)?;
        Ok(UnitInfo {
            id: row.get(0)?,
            name: row.get(1)?,
            symbol: row.get(2)?,
            allow_fractional: allow != 0,
        })
    })?;

    let mut result = Vec::new();
    for row in rows {
        result.push(row?);
    }
    Ok(result)
}

pub fn get_unit(conn: &Connection, unit_id: &str) -> Result<Option<UnitInfo>> {
    let normalized = unit_id.trim().to_uppercase();
    let mut stmt = conn.prepare(
        "SELECT id, name, symbol, allow_fractional FROM units WHERE id = ?1 OR symbol = ?1",
    )?;
    let mut rows = stmt.query_map([&normalized], |row| {
        let allow: i64 = row.get(3)?;
        Ok(UnitInfo {
            id: row.get(0)?,
            name: row.get(1)?,
            symbol: row.get(2)?,
            allow_fractional: allow != 0,
        })
    })?;

    if let Some(r) = rows.next() {
        Ok(Some(r?))
    } else {
        Ok(None)
    }
}
