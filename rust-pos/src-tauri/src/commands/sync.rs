//! Comandos de sync.

use super::prelude::*;
use super::{require_permission, require_session};

#[tauri::command]
pub(crate) fn sync_status(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    build_sync_status(&state, &store)
}

fn build_sync_status(state: &AppState, store: &Store) -> Result<Value, String> {
    let conflicts: i64 = store
        .conn
        .query_row("SELECT COUNT(*) FROM event_conflicts", [], |r| r.get(0))
        .unwrap_or(0);
    Ok(json!({
        "device": {
            "id": store.device_id,
            "name": store.device_name,
            "short_code": store.short_code,
            "events": store.event_count().map_err(|e| e.to_string())?,
            "data_dir": state.data_dir.to_string_lossy(),
        },
        "port": state.port,
        "ip": local_ip_address::local_ip().map(|ip| ip.to_string()).unwrap_or_default(),
        "token": store.sync_token,
        "peers": peers_json(&store.conn).map_err(|e| e.to_string())?,
        "heads": store.heads().map_err(|e| e.to_string())?,
        "conflicts": conflicts,
    }))
}

#[tauri::command]
pub(crate) async fn sync_now(
    state: State<'_, Arc<AppState>>,
    device_id: String,
) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || run_sync(&state, &device_id))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) fn trigger_sync_all(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    state
        .trigger
        .send(SyncTrigger::All)
        .map_err(|e| e.to_string())
}

/// Un único hilo que sincroniza cuando hay cambios o aparece un equipo.
/// No hay latidos: si no pasa nada, no hay tráfico en la red.
pub(crate) fn sync_worker(rx: Receiver<SyncTrigger>, state: Arc<AppState>, app: tauri::AppHandle) {
    while let Ok(first) = rx.recv() {
        // Espera un poco para juntar cambios seguidos (por ejemplo, una venta
        // con varias líneas) y sincronizarlos en una sola ronda.
        std::thread::sleep(Duration::from_millis(400));
        let mut batch = vec![first];
        while let Ok(next) = rx.try_recv() {
            batch.push(next);
        }

        let mut everyone = false;
        let mut targets: Vec<String> = Vec::new();
        for trigger in batch {
            match trigger {
                SyncTrigger::Local | SyncTrigger::All => everyone = true,
                SyncTrigger::Seen { device_id, address } => {
                    lock(&state.online).insert(device_id.clone());
                    if !paired_peer_ids(&state).contains(&device_id) {
                        // Un equipo sin emparejar solo se anuncia; no se sincroniza.
                        link::set_link(&state, "new_device", "Hay un equipo nuevo en la red");
                        continue;
                    }
                    remember_address(&state, &device_id, &address);
                    if !targets.contains(&device_id) {
                        targets.push(device_id);
                    }
                }
                SyncTrigger::Gone { device_id } => {
                    lock(&state.online).remove(&device_id);
                    if paired_peer_ids(&state).contains(&device_id) {
                        let name = peer_name(&state, &device_id);
                        link::set_link(&state, "away", &format!("{name} está fuera de línea"));
                    }
                }
            }
        }
        if everyone {
            targets = paired_peer_ids(&state);
        }

        for device_id in targets {
            let payload = match run_sync(&state, &device_id) {
                Ok(result) => result,
                Err(error) => json!({"device_id": device_id, "error": error}),
            };
            let _ = app.emit("sync-finished", payload);
        }
    }
}

#[tauri::command]
pub(crate) fn current_link(state: State<'_, Arc<AppState>>) -> Result<link::LinkInfo, String> {
    Ok(link::current(&state))
}

#[tauri::command]
pub(crate) fn rename_device(
    state: State<'_, Arc<AppState>>,
    name: String,
) -> Result<Value, String> {
    require_permission(&state, pos_core::Permission::Configuracion)?;
    let renamed = do_rename_device(&state, &name)?;
    let _ = state.trigger.send(SyncTrigger::Local);
    Ok(json!({"name": renamed}))
}

fn do_rename_device(state: &AppState, name: &str) -> Result<String, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    store
        .set_device_name(name.trim())
        .map_err(|e| e.to_string())?;
    Ok(store.device_name.clone())
}

pub(crate) fn peers_json(conn: &Connection) -> rusqlite::Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT device_id, name, address, last_seen, last_result FROM peers
         ORDER BY last_seen DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(json!({
            "device_id": row.get::<_, String>(0)?,
            "name": row.get::<_, String>(1)?,
            "address": row.get::<_, String>(2)?,
            "last_seen": row.get::<_, Option<i64>>(3)?,
            "last_result": row.get::<_, String>(4)?,
        }))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}
