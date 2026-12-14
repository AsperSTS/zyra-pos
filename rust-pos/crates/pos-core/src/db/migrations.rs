//! Sistema de migraciones versionadas de SQLite usando `PRAGMA user_version`.
//!
//! Cada migración se ejecuta dentro de su propia transacción.
//! Si falla, la transacción revierte y la versión no se incrementa.

use super::schema_later::{
    SCHEMA_CIERRE_SIN_CONTEO, SCHEMA_CONMUTATIVIDAD, SCHEMA_INDICES_RENDIMIENTO,
    SCHEMA_INDICES_SIN_DUPLICADOS, SCHEMA_ORDERS, SCHEMA_PROMOTIONS, SCHEMA_PROMOTION_DELETES,
    SCHEMA_QUARANTINE_DETERMINISTA,
};
use super::schema_v2::SCHEMA_V2;
use rusqlite::Connection;

pub const MIGRATIONS: &[(&str, &str)] = &[
    ("M001_esquema_v2", SCHEMA_V2),
    ("M002_orders", SCHEMA_ORDERS),
    ("M003_promotions", SCHEMA_PROMOTIONS),
    ("M004_proyecciones_conmutativas", SCHEMA_CONMUTATIVIDAD),
    (
        "M005_quarantine_determinista",
        SCHEMA_QUARANTINE_DETERMINISTA,
    ),
    ("M006_indices_rendimiento", SCHEMA_INDICES_RENDIMIENTO),
    ("M007_cierre_sin_conteo", SCHEMA_CIERRE_SIN_CONTEO),
    ("M008_indices_sin_duplicados", SCHEMA_INDICES_SIN_DUPLICADOS),
    ("M009_promotion_deletes", SCHEMA_PROMOTION_DELETES),
];

/// Ejecuta las migraciones pendientes en orden según `PRAGMA user_version`.
pub fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    let current_version: u32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;

    for (idx, (_name, sql)) in MIGRATIONS.iter().enumerate() {
        let target_version = (idx + 1) as u32;
        if target_version > current_version {
            // Todo o nada: un corte de luz a media migración no deja el esquema a medias.
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", target_version)?;
            tx.commit()?;
        }
    }
    Ok(())
}

pub fn seed_default_units(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "INSERT OR IGNORE INTO units (id, name, symbol, allow_fractional) VALUES
            ('PZA', 'Pieza', 'PZA', 0),
            ('PIEZA', 'Pieza', 'PZA', 0),
            ('KG', 'Kilogramo', 'KG', 1),
            ('G', 'Gramo', 'G', 1),
            ('L', 'Litro', 'L', 1),
            ('ML', 'Mililitro', 'ML', 1),
            ('M', 'Metro', 'M', 1),
            ('CM', 'Centímetro', 'CM', 1);",
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
