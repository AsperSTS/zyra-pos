//! Importación de catálogo y clientes desde CSV o Excel (T7.8). Solo el dueño.

use pos_import::tabular::{self, Mapping};

use super::prelude::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ImportTableInput {
    file_base64: String,
    file_name: String,
    /// `catalog` o `customers`.
    kind: String,
    /// Si falta, se propone según los encabezados.
    mapping: Option<Mapping>,
}

fn owner(state: &AppState) -> Result<pos_core::Actor, AppError> {
    let actor = current_actor(state)?;
    if actor.role != pos_core::Role::Owner {
        return Err(pos_core::CoreError::Permission("dueño".into()).into());
    }
    Ok(actor)
}

fn bytes_of(input: &ImportTableInput) -> Result<Vec<u8>, AppError> {
    use base64::engine::general_purpose::STANDARD;
    base64::Engine::decode(&STANDARD, input.file_base64.trim())
        .map_err(|e| AppError::new("validation_error", format!("Base64 inválido: {e}")))
}

#[tauri::command]
pub(crate) fn import_table_preview(
    state: State<'_, Arc<AppState>>,
    input: ImportTableInput,
) -> Result<Value, AppError> {
    owner(&state)?;
    let (name, kind) = (&input.file_name, &input.kind);
    tabular::preview_file(&bytes_of(&input)?, name, kind, input.mapping.clone())
        .map_err(|m| AppError::new("validation_error", m))
}

fn run_import(state: &AppState, input: ImportTableInput) -> Result<Value, AppError> {
    let actor = owner(state)?;
    let (name, kind) = (&input.file_name, &input.kind);
    let mut store = lock(&state.store);
    tabular::import_file(
        &actor,
        &mut store,
        &bytes_of(&input)?,
        name,
        kind,
        input.mapping.clone(),
    )
    .map_err(|m| AppError::new("import_error", m))
}

#[tauri::command]
pub(crate) fn import_table_apply(
    state: State<'_, Arc<AppState>>,
    input: ImportTableInput,
) -> Result<Value, AppError> {
    run_import(&state, input)
}
