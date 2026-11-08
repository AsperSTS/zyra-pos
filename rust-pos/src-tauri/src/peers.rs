//! Registro local de equipos emparejados (tabla `peers`). Es estado del equipo, no del negocio:
//! no pasa por el log de eventos. Todo el SQL de `peers` vive aquí.

use pos_core::now_ms;
use rusqlite::{params, Connection};

use crate::state::{lock, AppState};

/// Alta o actualización de un equipo emparejado con su clave de sesión.
pub fn upsert_peer(
    conn: &Connection,
    device_id: &str,
    name: &str,
    address: &str,
    secret: &str,
    now: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO peers (device_id, name, address, last_seen, last_result, secret)
         VALUES (?1, ?2, ?3, ?4, '', ?5)
         ON CONFLICT(device_id) DO UPDATE SET
            name = excluded.name, address = excluded.address,
            secret = excluded.secret, last_seen = excluded.last_seen",
        params![device_id, name, address, now, secret],
    )?;
    Ok(())
}

/// Ids de los equipos con clave compartida (ya emparejados).
pub fn paired_peer_ids(state: &AppState) -> Vec<String> {
    let store = lock(&state.store);
    let Ok(mut stmt) = store
        .conn
        .prepare("SELECT device_id FROM peers WHERE secret != ''")
    else {
        return Vec::new();
    };
    stmt.query_map([], |row| row.get::<_, String>(0))
        .map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default()
}

/// Recuerda la última dirección y hora en que se vio al equipo.
pub fn remember_address(state: &AppState, device_id: &str, address: &str) {
    let store = lock(&state.store);
    let _ = store.conn.execute(
        "UPDATE peers SET address = ?2, last_seen = ?3 WHERE device_id = ?1 AND secret != ''",
        params![device_id, address, now_ms()],
    );
}

/// Guarda el nombre actual que mandó el otro equipo.
pub fn rename_peer(conn: &Connection, device_id: &str, name: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE peers SET name = ?2 WHERE device_id = ?1",
        params![device_id, name],
    )?;
    Ok(())
}
