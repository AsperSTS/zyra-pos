//! Comandos de impresión de tickets, cajón y etiquetas.

use super::prelude::*;
use super::{authorize, require_permission, require_session};

/// Abre el diálogo de impresión nativo del sistema en escritorio.
#[tauri::command]
pub(crate) fn print_ticket(
    state: State<'_, Arc<AppState>>,
    window: tauri::WebviewWindow,
) -> Result<String, String> {
    require_permission(&state, pos_core::Permission::Vender)?;
    do_print_window(&window)
}

fn do_print_window(window: &tauri::WebviewWindow) -> Result<String, String> {
    #[cfg(desktop)]
    {
        window.print().map_err(|e| e.to_string())?;
        Ok("impreso".to_string())
    }
    #[cfg(mobile)]
    {
        let _ = window;
        Ok("no-disponible".to_string())
    }
}

#[tauri::command]
pub(crate) fn get_printer_settings(
    state: State<'_, Arc<AppState>>,
) -> Result<printer::PrinterSettings, AppError> {
    require_session(&state)?;
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    Ok(printer::get_printer_settings_from_db(&store.conn))
}

#[tauri::command]
pub(crate) fn save_printer_settings(
    state: State<'_, Arc<AppState>>,
    settings: printer::PrinterSettings,
) -> Result<printer::PrinterResult, AppError> {
    do_save_printer_settings(&state, &settings)
}

fn do_save_printer_settings(
    state: &AppState,
    settings: &printer::PrinterSettings,
) -> Result<printer::PrinterResult, AppError> {
    let actor = current_actor(state)?;
    let mut store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    printer::save_printer_settings_in_db(&actor, &mut store, settings)
        .map_err(AppError::internal)?;
    Ok(printer::PrinterResult {
        success: true,
        message: "Configuración de impresora guardada.".to_string(),
    })
}

#[tauri::command]
pub(crate) fn test_printer(
    state: State<'_, Arc<AppState>>,
    settings: printer::PrinterSettings,
) -> Result<printer::PrinterResult, AppError> {
    authorize(&state, pos_core::Permission::Configuracion)?;
    printer::test_printer_connection(&settings.ip, settings.port, settings.paper_width)
        .map_err(AppError::internal)
}

/// Imprime ticket liberando el lock de SQLite antes de conectar por TCP (B35).
#[tauri::command]
pub(crate) fn print_sale_ticket(
    state: State<'_, Arc<AppState>>,
    sale_id: String,
) -> Result<printer::PrinterResult, AppError> {
    authorize(&state, pos_core::Permission::Vender)?;
    let prep = {
        let store = state
            .store
            .lock()
            .map_err(|e| AppError::internal(e.to_string()))?;
        printer::prepare_sale_ticket(&store.conn, &sale_id).map_err(AppError::internal)?
    };
    printer::send_prepared_ticket(prep).map_err(AppError::internal)
}

/// Envía pulso para abrir cajón liberando el lock de SQLite antes de conectar por TCP (B35).
#[tauri::command]
pub(crate) fn open_cash_drawer(
    state: State<'_, Arc<AppState>>,
) -> Result<printer::PrinterResult, AppError> {
    authorize(&state, pos_core::Permission::Vender)?;
    let cfg = {
        let store = state
            .store
            .lock()
            .map_err(|e| AppError::internal(e.to_string()))?;
        printer::get_printer_settings_from_db(&store.conn)
    };
    printer::send_open_drawer(&cfg).map_err(AppError::internal)
}

#[tauri::command]
pub(crate) fn get_available_label_layouts() -> Result<Vec<pos_print::LabelLayout>, AppError> {
    Ok(labels::list_available_layouts())
}

#[tauri::command]
pub(crate) fn generate_labels_pdf(
    state: State<'_, Arc<AppState>>,
    input: labels::GenerateLabelsInput,
) -> Result<labels::GeneratedPdfResult, AppError> {
    authorize(&state, pos_core::Permission::ImprimirCodigos)?;
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    labels::generate_labels_pdf_job(&store.conn, &input).map_err(AppError::internal)
}

#[tauri::command]
pub(crate) fn generate_code_sheet_pdf(
    state: State<'_, Arc<AppState>>,
    product_ids: Option<Vec<String>>,
) -> Result<labels::GeneratedPdfResult, AppError> {
    authorize(&state, pos_core::Permission::ImprimirCodigos)?;
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    labels::generate_code_sheet_pdf_job(&store.conn, product_ids.as_deref())
        .map_err(AppError::internal)
}

#[tauri::command]
pub(crate) fn save_and_reveal_pdf(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    filename: String,
    base64: String,
) -> Result<String, AppError> {
    authorize(&state, pos_core::Permission::ImprimirCodigos)?;
    labels::save_and_reveal_pdf(&app, &filename, &base64).map_err(AppError::internal)
}
