//! Comandos de printing.

use super::prelude::*;

/// Abre el diálogo de impresión nativo del sistema en escritorio.
///
/// `window.print()` dentro del WebView no siempre abre el diálogo en macOS;
/// esta ruta usa la impresión de WebKit a través de Tauri. En el teléfono no
/// existe impresión directa: el ticket se comparte o se manda a una app externa.
#[tauri::command]
pub(crate) fn print_ticket(window: tauri::WebviewWindow) -> Result<String, String> {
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
    let actor = current_actor(&state)?;
    let mut store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    printer::save_printer_settings_in_db(&actor, &mut store, &settings)
        .map_err(AppError::internal)?;
    Ok(printer::PrinterResult {
        success: true,
        message: "Configuración de impresora guardada.".to_string(),
    })
}

#[tauri::command]
pub(crate) fn test_printer(
    settings: printer::PrinterSettings,
) -> Result<printer::PrinterResult, AppError> {
    printer::test_printer_connection(&settings.ip, settings.port, settings.paper_width)
        .map_err(AppError::internal)
}

#[tauri::command]
pub(crate) fn print_sale_ticket(
    state: State<'_, Arc<AppState>>,
    sale_id: String,
) -> Result<printer::PrinterResult, AppError> {
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    printer::print_sale_ticket_job(&store.conn, &sale_id).map_err(AppError::internal)
}

#[tauri::command]
pub(crate) fn open_cash_drawer(
    state: State<'_, Arc<AppState>>,
) -> Result<printer::PrinterResult, AppError> {
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    printer::open_cash_drawer_job(&store.conn).map_err(AppError::internal)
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
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    labels::generate_labels_pdf_job(&store.conn, &input).map_err(AppError::internal)
}

#[tauri::command]
pub(crate) fn generate_code_sheet_pdf(
    state: State<'_, Arc<AppState>>,
) -> Result<labels::GeneratedPdfResult, AppError> {
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    labels::generate_code_sheet_pdf_job(&store.conn).map_err(AppError::internal)
}
