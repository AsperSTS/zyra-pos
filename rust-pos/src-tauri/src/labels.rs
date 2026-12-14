//! Módulo de generación de etiquetas adhesivas y códigos EAN-13 (T7.4).

use base64::{engine::general_purpose::STANDARD, Engine as _};
use pos_core::auth::Actor;
use pos_core::ops::catalog::add_barcode;
use pos_core::queries::settings::get_setting;
use pos_core::store::Store;
use pos_print::barcode::ean13::generate_internal_ean13;
pub use pos_print::labels::layout::{
    find_layout, get_available_layouts, layout_carta_30, summary, GenerateLabelsInput,
    GeneratedPdfResult, LabelItem, LabelLayout, MAX_COPIES,
};
use pos_print::labels::pdf::generate_labels_pdf;
use pos_print::labels::sheet::generate_code_sheet_pdf;
use rusqlite::Connection;

/// Genera y asigna un código EAN-13 interno con prefijo 2 a un producto (R9).
pub fn assign_product_internal_ean13(
    actor: &Actor,
    store: &mut Store,
    product_id: &str,
) -> Result<String, String> {
    let (internal_code, current_barcode): (Option<String>, String) = store
        .conn
        .query_row(
            "SELECT internal_code, barcode FROM products WHERE id = ?1",
            [product_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| format!("Producto '{}' no encontrado: {}", product_id, e))?;

    let base_code = internal_code
        .filter(|c| !c.trim().is_empty())
        .unwrap_or_else(|| product_id.to_string());

    let ean13 = generate_internal_ean13(&base_code).map_err(|e| e.to_string())?;

    if current_barcode == ean13 {
        return Ok(ean13);
    }

    add_barcode(actor, store, product_id, &ean13, "EAN-13 Interno").map_err(|e| e.to_string())?;

    Ok(ean13)
}

/// Consulta los productos solicitados y construye la lista plana de etiquetas con copias.
fn query_label_items(
    conn: &Connection,
    product_ids: &[String],
    copies: usize,
) -> Result<Vec<LabelItem>, String> {
    let clamped_copies = copies.clamp(1, MAX_COPIES);
    let mut items = Vec::new();

    for pid in product_ids {
        let res = conn.query_row(
            "SELECT name, barcode, internal_code, price_cents FROM products WHERE id = ?1",
            [pid],
            |r| {
                let name: String = r.get(0)?;
                let barcode: String = r.get(1)?;
                let internal_code: Option<String> = r.get(2)?;
                let price: i64 = r.get(3)?;
                let code_str = internal_code.unwrap_or_default();
                let display_code = if barcode.trim().is_empty() {
                    code_str
                } else {
                    barcode
                };
                Ok((name, display_code, price))
            },
        );

        if let Ok((name, display_code, price)) = res {
            let label = LabelItem {
                code: display_code,
                name,
                price_cents: price,
                is_qr: false,
            };
            for _ in 0..clamped_copies {
                items.push(label.clone());
            }
        }
    }

    Ok(items)
}

/// Convierte milisegundos Unix en fecha ISO `AAAA-MM-DD` (UTC).
fn today_iso() -> String {
    let days = pos_core::now_ms().div_euclid(86_400_000);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

fn human_layout_name(key: &str) -> &str {
    match key {
        "carta30" => "Carta 30",
        "carta48" => "Carta 48",
        "a4_65" => "A4 65",
        "rollo50x25" => "Rollo 5x2.5cm",
        other => other,
    }
}

/// Guarda un PDF en la carpeta de Descargas y lo muestra en el explorador del sistema.
pub fn save_and_reveal_pdf(
    app: &tauri::AppHandle,
    filename: &str,
    base64_str: &str,
) -> Result<String, String> {
    use tauri::Manager;
    use tauri_plugin_opener::OpenerExt;

    let safe_name = std::path::Path::new(filename)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("etiquetas.pdf");
    let bytes = STANDARD
        .decode(base64_str)
        .map_err(|e| format!("PDF inválido: {e}"))?;
    let dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().document_dir())
        .or_else(|_| app.path().app_data_dir())
        .map_err(|e| format!("No se pudo ubicar la carpeta de descargas: {e}"))?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("No se pudo crear la carpeta: {e}"))?;

    let mut path = dir.join(safe_name);
    if path.exists() {
        let stem = std::path::Path::new(safe_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("etiquetas");
        let ext = std::path::Path::new(safe_name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("pdf");
        for idx in 2..=99 {
            let candidate = dir.join(format!("{stem} ({idx}).{ext}"));
            if !candidate.exists() {
                path = candidate;
                break;
            }
        }
    }

    std::fs::write(&path, &bytes).map_err(|e| format!("No se pudo guardar el PDF: {e}"))?;
    #[cfg(any(target_os = "ios", target_os = "android"))]
    let _ = app.opener().open_path(path.to_string_lossy(), None::<&str>);
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    let _ = app.opener().reveal_item_in_dir(&path);

    Ok(path.to_string_lossy().into_owned())
}

/// Genera el documento PDF de etiquetas adhesivas y lo retorna codificado en base64.
pub fn generate_labels_pdf_job(
    conn: &Connection,
    input: &GenerateLabelsInput,
) -> Result<GeneratedPdfResult, String> {
    let layout = find_layout(&input.layout_key).unwrap_or_else(layout_carta_30);
    let items = query_label_items(conn, &input.product_ids, input.copies)?;

    if items.is_empty() {
        return Err("No se seleccionó ningún producto para generar etiquetas.".to_string());
    }

    let pdf_bytes = generate_labels_pdf(&items, &layout, input.show_price);
    let summary_text = summary(&items, Some(&layout));
    let base64_str = STANDARD.encode(&pdf_bytes);

    Ok(GeneratedPdfResult {
        base64: base64_str,
        filename: format!(
            "Etiquetas {} - {}.pdf",
            human_layout_name(&layout.key),
            today_iso()
        ),
        summary: summary_text,
    })
}

/// Genera el documento PDF de la hoja de códigos de caja para los productos seleccionados
/// (o, si no se pasan IDs, para productos sin código de fábrica).
pub fn generate_code_sheet_pdf_job(
    conn: &Connection,
    product_ids: Option<&[String]>,
) -> Result<GeneratedPdfResult, String> {
    let items = if let Some(ids) = product_ids.filter(|ids| !ids.is_empty()) {
        query_label_items(conn, ids, 1)?
    } else {
        let mut stmt = conn
            .prepare(
                "SELECT name, barcode, internal_code, price_cents FROM products ORDER BY name ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let name: String = r.get(0)?;
                let barcode: String = r.get(1)?;
                let internal_code: Option<String> = r.get(2)?;
                let price: i64 = r.get(3)?;
                let code_str = internal_code.unwrap_or_default();
                let is_internal = barcode.trim().is_empty()
                    || barcode == code_str
                    || barcode.starts_with("20000");
                let display_code = if barcode.trim().is_empty() {
                    code_str
                } else {
                    barcode
                };
                Ok((name, display_code, price, is_internal))
            })
            .map_err(|e| e.to_string())?;

        let mut internal_items = Vec::new();
        for r in rows {
            let (name, display_code, price, is_internal) = r.map_err(|e| e.to_string())?;
            if is_internal {
                internal_items.push(LabelItem {
                    code: display_code,
                    name,
                    price_cents: price,
                    is_qr: false,
                });
            }
        }
        internal_items
    };

    if items.is_empty() {
        return Err("No hay productos seleccionados para la hoja de códigos.".to_string());
    }

    let biz_name = get_setting(conn, "business_name")
        .ok()
        .flatten()
        .unwrap_or_else(|| "TIENDA DEMO".to_string());

    let pdf_bytes = generate_code_sheet_pdf(&items, &biz_name);
    let summary_text = summary(&items, None);
    let base64_str = STANDARD.encode(&pdf_bytes);

    Ok(GeneratedPdfResult {
        base64: base64_str,
        filename: format!("Hoja de codigos para caja - {}.pdf", today_iso()),
        summary: summary_text,
    })
}

/// Retorna el catálogo completo de plantillas de etiquetas disponibles.
pub fn list_available_layouts() -> Vec<LabelLayout> {
    get_available_layouts()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pos_core::auth::Role;
    use pos_core::ops::catalog::{upsert_product, ProductInput};

    fn test_actor() -> Actor {
        let now = pos_core::now_ms();
        Actor::new("usr-owner", "Dueño", Role::Owner, now).with_step_up(now)
    }

    #[test]
    fn asignacion_de_ean13_interno_a_producto() {
        let mut store = Store::open_memory("Tienda").expect("store en memoria");
        let actor = test_actor();

        let val = upsert_product(
            &actor,
            &mut store,
            ProductInput {
                id: None,
                name: "COCA COLA 600ML".to_string(),
                barcode: None,
                internal_code: Some("00042".to_string()),
                category: Some("Bebidas".to_string()),
                price_cents: 1800,
                cost_cents: Some(1200),
                unit: Some("PIEZA".to_string()),
                stock_min_milli: Some(5000),
                active: Some(true),
                barcodes: None,
                initial_stock_milli: None,
                sat_key: None,
                sat_unit: None,
            },
        )
        .expect("producto creado");
        let pid = val["id"].as_str().expect("id").to_string();

        let ean13 = assign_product_internal_ean13(&actor, &mut store, &pid).expect("asignar ean13");
        assert_eq!(ean13.len(), 13);
        assert!(ean13.starts_with('2'));

        let stored_in_barcodes: bool = store
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM product_barcodes WHERE product_id = ?1 AND barcode = ?2)",
                [&pid, &ean13],
                |r| r.get(0),
            )
            .expect("leer product_barcodes");
        assert!(stored_in_barcodes);
    }

    #[test]
    fn generacion_de_pdf_de_etiquetas_job() {
        let mut store = Store::open_memory("Tienda").expect("store en memoria");
        let actor = test_actor();

        let val = upsert_product(
            &actor,
            &mut store,
            ProductInput {
                id: None,
                name: "PAPAS LAYS 45G".to_string(),
                barcode: Some("7501000123456".to_string()),
                internal_code: Some("00001".to_string()),
                category: Some("Botanas".to_string()),
                price_cents: 2200,
                cost_cents: Some(1500),
                unit: Some("PIEZA".to_string()),
                stock_min_milli: Some(5000),
                active: Some(true),
                barcodes: None,
                initial_stock_milli: None,
                sat_key: None,
                sat_unit: None,
            },
        )
        .expect("producto creado");
        let pid = val["id"].as_str().expect("id").to_string();

        let input = GenerateLabelsInput {
            product_ids: vec![pid],
            copies: 3,
            layout_key: "carta30".to_string(),
            show_price: true,
        };

        let result = generate_labels_pdf_job(&store.conn, &input).expect("generar pdf");
        assert!(result.filename.starts_with("Etiquetas Carta 30 - "));
        assert!(result.filename.ends_with(".pdf"));
        assert!(result.summary.contains("3 etiqueta"));
        let decoded = STANDARD.decode(&result.base64).expect("base64 valido");
        assert!(decoded.starts_with(b"%PDF-1.4"));
    }

    #[test]
    fn generacion_de_hoja_de_codigos_de_caja_job() {
        let mut store = Store::open_memory("Tienda").expect("store en memoria");
        let actor = test_actor();

        upsert_product(
            &actor,
            &mut store,
            ProductInput {
                id: None,
                name: "AGUACATE HASS".to_string(),
                barcode: None,
                internal_code: Some("00099".to_string()),
                category: Some("Frutas".to_string()),
                price_cents: 6500,
                cost_cents: Some(4000),
                unit: Some("KG".to_string()),
                stock_min_milli: Some(10000),
                active: Some(true),
                barcodes: None,
                initial_stock_milli: None,
                sat_key: None,
                sat_unit: None,
            },
        )
        .expect("producto creado");

        let result = generate_code_sheet_pdf_job(&store.conn, None).expect("generar hoja codigos");
        assert!(result.filename.starts_with("Hoja de codigos para caja - "));
        assert!(result.filename.ends_with(".pdf"));
        assert!(result.summary.contains("1 producto"));
        assert!(result.summary.contains("1 hoja"));
        let decoded = STANDARD.decode(&result.base64).expect("base64 valido");
        assert!(decoded.starts_with(b"%PDF-1.4"));
    }
}
