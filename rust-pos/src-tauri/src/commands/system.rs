//! Comandos de administración del sistema y diagnóstico.

use super::prelude::*;
use super::require_session;

#[tauri::command]
pub(crate) async fn bootstrap(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    require_session(&state).map_err(|e| e.to_string())?;
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let store = st.store.lock().map_err(|e| e.to_string())?;
        build_bootstrap_data(&st, &store)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn build_bootstrap_data(state: &AppState, store: &Store) -> Result<Value, String> {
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
    let actor = current_actor(&state)?;
    let dir = state.data_dir.join("backups");
    let store = lock(&state.store);
    let path = pos_core::backup::create_backup(&actor, &store, &dir).map_err(|e| e.to_string())?;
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
    do_debug_state(&state)
}

fn do_debug_state(state: &AppState) -> Result<Value, String> {
    let actor = current_actor(state)?;
    let store = lock(&state.store);
    pos_core::auth::require(
        &actor,
        pos_core::Permission::GestionarUsuarios,
        store.clock.now_ms(),
    )
    .map_err(|e| e.to_string())?;
    let (hash, events, heads) = (
        store.state_hash().map_err(|e| e.to_string())?,
        store.event_count().map_err(|e| e.to_string())?,
        store.heads().map_err(|e| e.to_string())?,
    );
    Ok(json!({ "hash": hash, "events": events, "heads": heads }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ImportEleventaInput {
    pub fdb_base64: Option<String>,
    pub fdb_path: Option<String>,
}

#[tauri::command]
pub(crate) fn import_eleventa(
    state: State<'_, Arc<AppState>>,
    input: ImportEleventaInput,
) -> Result<Value, AppError> {
    do_import_eleventa(&state, input)
}

fn do_import_eleventa(state: &AppState, input: ImportEleventaInput) -> Result<Value, AppError> {
    let actor = current_actor(state)?;
    if actor.role != pos_core::Role::Owner {
        return Err(pos_core::CoreError::Permission("dueño".into()).into());
    }
    let db = if let Some(b64) = input.fdb_base64.as_deref() {
        use base64::engine::general_purpose::STANDARD;
        let bytes = STANDARD
            .decode(b64.trim())
            .map_err(|e| AppError::new("validation_error", format!("Base64 inválido: {e}")))?;
        pos_import::fdb::FdbFile::from_bytes("eleventa.fdb", bytes)
            .map_err(|e| AppError::new("import_error", e.to_string()))?
    } else if let Some(path) = input.fdb_path.as_deref() {
        pos_import::fdb::FdbFile::open(path)
            .map_err(|e| AppError::new("import_error", e.to_string()))?
    } else {
        return Err(AppError::new(
            "validation_error",
            "Seleccione un archivo .fdb de Eleventa.",
        ));
    };
    let mut store = lock(&state.store);
    let products = pos_import::import_eleventa_into_store(&db, &mut store)?;
    Ok(json!({ "ok": true, "products": products }))
}
