//! Configuración y migraciones de base de datos SQLite.

pub mod collation;
pub mod migrations;
mod schema_later;
mod schema_v2;

use rusqlite::Connection;
use std::time::Duration;

pub use migrations::migrate;

/// Configura PRAGMAs obligatorias para concurrencia y durabilidad en SQLite.
pub fn configure(conn: &Connection) -> rusqlite::Result<()> {
    conn.busy_timeout(Duration::from_secs(5))?;
    collation::register(conn)?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA synchronous=FULL;
         PRAGMA foreign_keys=OFF;
         PRAGMA temp_store=MEMORY;",
    )?;
    Ok(())
}
