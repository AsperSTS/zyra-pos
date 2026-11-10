//! Comandos del respaldo en Google Drive (R73). La lógica vive en `crate::drive`.

use super::prelude::*;
use crate::drive::service;
use crate::drive::tokens::KeyringStore;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct DriveConfigInput {
    client_id: String,
    client_secret: String,
    frequency: String,
    enabled: bool,
}

#[tauri::command]
pub(crate) fn drive_status(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    service::status(&lock(&state.store), &KeyringStore)
}

#[tauri::command]
pub(crate) fn drive_configure(
    state: State<'_, Arc<AppState>>,
    input: DriveConfigInput,
) -> Result<(), String> {
    let actor = current_actor(&state)?;
    let (id, secret, freq) = (&input.client_id, &input.client_secret, &input.frequency);
    service::configure(&actor, &lock(&state.store), id, secret, freq, input.enabled)
}

#[tauri::command]
pub(crate) async fn drive_connect(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let (id, secret) = service::client_creds(&actor, &lock(&state.store))?;
    let open = move |url: &str| open_in_browser(&app, url);
    let run = move || service::connect(&id, &secret, &KeyringStore, &open);
    let done = tauri::async_runtime::spawn_blocking(run).await;
    let code = done.map_err(|e| e.to_string())??.new_recovery_code;
    Ok(json!({ "recoveryCode": code }))
}

fn open_in_browser(app: &tauri::AppHandle, url: &str) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn drive_disconnect(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    current_actor(&state)?;
    service::disconnect(&KeyringStore)
}

#[tauri::command]
pub(crate) async fn drive_backup_now(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let actor = current_actor(&state)?;
    let st = state.inner().clone();
    let name = tauri::async_runtime::spawn_blocking(move || {
        let dir = st.data_dir.join("drive-tmp");
        service::backup_now(&actor, &st.store, &KeyringStore, &dir)
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(json!({ "name": name }))
}

/// Cada hora revisa si toca respaldar. Solo corre con una sesión abierta que tenga permiso.
#[cfg(desktop)]
pub(crate) fn auto_backup_loop(state: Arc<AppState>) {
    loop {
        std::thread::sleep(Duration::from_secs(3600));
        let Some(actor) = lock(&state.current_actor).clone() else {
            continue;
        };
        let dir = state.data_dir.join("drive-tmp");
        let due = service::due_now(&lock(&state.store), &KeyringStore);
        if due.unwrap_or(false) {
            let _ = service::backup_now(&actor, &state.store, &KeyringStore, &dir);
        }
    }
}
