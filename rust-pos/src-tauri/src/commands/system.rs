//! Comandos de system.

use super::prelude::*;
use super::require_session;

#[tauri::command]
pub(crate) fn bootstrap(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    let mut value = queries::bootstrap(&store.conn, &store.device_id)?;
    value["device"] = json!({
        "id": store.device_id,
        "name": store.device_name,
        "short_code": store.short_code,
        "events": store.event_count().map_err(|e| e.to_string())?,
        "data_dir": state.data_dir.to_string_lossy(),
    });
    value["sync"] = json!({
        "port": state.port,
        "ip": local_ip_address::local_ip().map(|ip| ip.to_string()).unwrap_or_default(),
        "peers": super::sync::peers_json(&store.conn).map_err(|e| e.to_string())?,
    });
    Ok(value)
}

#[tauri::command]
pub(crate) fn check_compatibility(state: State<'_, Arc<AppState>>) -> compat::CompatReport {
    compat::generate_compat_report(&state.data_dir, state.port)
}

#[tauri::command]
pub(crate) fn export_backup(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let dir = state.data_dir.join("backups");
    let store = lock(&state.store);
    // Respaldo del núcleo: exige permiso, es atómico, deja manifiesto y aplica la retención (R73).
    let path = pos_core::backup::create_backup(&current_actor(&state)?, &store, &dir)
        .map_err(|e| e.to_string())?;
    Ok(json!({"path": path.to_string_lossy()}))
}

#[tauri::command]
pub(crate) fn seed_demo_data(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let mut store = lock(&state.store);
    pos_core::auth::require(
        &actor,
        pos_core::Permission::GestionarUsuarios,
        store.clock.now_ms(),
    )
    .map_err(|e| e.to_string())?;
    let count = seed::seed_demo(&mut store).map_err(|e| e.to_string())?;
    Ok(json!({"created": count}))
}

#[tauri::command]
pub(crate) fn rebuild_projections(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let mut store = lock(&state.store);
    pos_core::auth::require(
        &actor,
        pos_core::Permission::GestionarUsuarios,
        store.clock.now_ms(),
    )
    .map_err(|e| e.to_string())?;
    store.rebuild().map_err(|e| e.to_string())?;
    Ok(json!({"hash": store.state_hash().map_err(|e| e.to_string())?}))
}

#[tauri::command]
pub(crate) fn debug_state(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let store = lock(&state.store);
    pos_core::auth::require(
        &actor,
        pos_core::Permission::GestionarUsuarios,
        store.clock.now_ms(),
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "hash": store.state_hash().map_err(|e| e.to_string())?,
        "events": store.event_count().map_err(|e| e.to_string())?,
        "heads": store.heads().map_err(|e| e.to_string())?,
    }))
}
