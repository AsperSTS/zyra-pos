//! Generador de hoja de códigos para pegar junto a la caja (T7.4).
//!
//! Permite al cajero escanear rápidamente con el lector Lozayi aquellos productos
//! que no traen código de barras de fábrica (escobas, comales, ropa suelta).

use crate::barcode::code128::{self, QUIET_ZONE};
use crate::labels::layout::{paginate, LabelItem, LETTER_H_MM, LETTER_W_MM};
use crate::labels::pdf::{escape_pdf_text, mm_to_pt};

pub const SHEET_ROWS_PER_PAGE: usize = 12;
pub const SHEET_MARGIN_MM: f64 = 14.0;
pub const SHEET_HEADER_MM: f64 = 24.0;
pub const SHEET_FOOTER_MM: f64 = 10.0;

/// Dibuja el código de barras Code 128 en el renglón de la hoja de códigos.
fn render_sheet_barcode(stream: &mut String, code: &str, x: f64, y: f64, max_w: f64, h: f64) {
    let modules = match code128::modules(code) {
        Ok(m) => m,
        Err(_) => return,
    };
    let total_mods = modules.iter().map(|&w| w as usize).sum::<usize>() + 2 * QUIET_ZONE;
    if total_mods == 0 {
        return;
    }

    let mod_pt = (max_w / total_mods as f64).min(1.3);
    let total_w = (total_mods as f64) * mod_pt;
    let mut curr_x = x + (max_w - total_w) / 2.0 + (QUIET_ZONE as f64) * mod_pt;

    let mut is_bar = true;
    for &mod_width in &modules {
        let width_pt = (mod_width as f64) * mod_pt;
        if is_bar {
            stream.push_str(&format!(
                "{:.2} {:.2} {:.2} {:.2} re f\n",
                curr_x, y, width_pt, h
            ));
        }
        curr_x += width_pt;
        is_bar = !is_bar;
    }
}

/// Genera el contenido vectorial para una página de la hoja de códigos.
fn build_sheet_page(
    page_items: &[LabelItem],
    page_num: usize,
    total_pages: usize,
    business_name: &str,
) -> String {
    let mut s = String::with_capacity(page_items.len() * 1024);
    s.push_str("0 0 0 rg\n"); // Negro

    let width_pt = mm_to_pt(LETTER_W_MM - 2.0 * SHEET_MARGIN_MM);
    let left_pt = mm_to_pt(SHEET_MARGIN_MM);
    let top_y_pt = mm_to_pt(LETTER_H_MM - SHEET_MARGIN_MM);

    // Encabezado
    s.push_str(&format!(
        "BT /F2 15 Tf 1 0 0 1 {:.2} {:.2} Tm ({}) Tj ET\n",
        left_pt,
        top_y_pt - 14.0,
        escape_pdf_text(business_name)
    ));
    s.push_str(&format!(
        "BT /F2 11 Tf 1 0 0 1 {:.2} {:.2} Tm ({}) Tj ET\n",
        left_pt + width_pt - mm_to_pt(35.0),
        top_y_pt - 14.0,
        escape_pdf_text("Hoja de códigos")
    ));
    s.push_str(&format!(
        "BT /F1 9 Tf 1 0 0 1 {:.2} {:.2} Tm ({}) Tj ET\n",
        left_pt,
        top_y_pt - 28.0,
        escape_pdf_text("Escanee desde aquí los productos que no traen código de barras.")
    ));

    // Renglones
    let usable_h_mm = LETTER_H_MM - 2.0 * SHEET_MARGIN_MM - SHEET_HEADER_MM - SHEET_FOOTER_MM;
    let row_h_pt = mm_to_pt(usable_h_mm / SHEET_ROWS_PER_PAGE as f64);
    let mut curr_y = top_y_pt - mm_to_pt(SHEET_HEADER_MM);
    let bar_w_pt = mm_to_pt(52.0);

    for item in page_items {
        // Línea divisoria
        s.push_str(&format!(
            "0.75 0.75 0.75 RG 0.5 w {:.2} {:.2} m {:.2} {:.2} l S 0 0 0 rg\n",
            left_pt,
            curr_y,
            left_pt + width_pt,
            curr_y
        ));

        let text_y = curr_y - 14.0;
        let safe_name: String = item.name.chars().take(32).collect();
        s.push_str(&format!(
            "BT /F2 11 Tf 1 0 0 1 {:.2} {:.2} Tm ({}) Tj ET\n",
            left_pt,
            text_y,
            escape_pdf_text(&safe_name)
        ));

        let price_str = format!("${:.2}", (item.price_cents as f64) / 100.0);
        let code_str = format!("Código {}", item.code);
        s.push_str(&format!(
            "BT /F2 10 Tf 1 0 0 1 {:.2} {:.2} Tm ({}  |  {}) Tj ET\n",
            left_pt,
            text_y - 14.0,
            escape_pdf_text(&price_str),
            escape_pdf_text(&code_str)
        ));

        let bar_x = left_pt + width_pt - bar_w_pt;
        let bar_y = curr_y - row_h_pt + 12.0;
        let bar_h = row_h_pt - 20.0;
        render_sheet_barcode(&mut s, &item.code, bar_x, bar_y, bar_w_pt, bar_h);

        // Texto bajo el código
        s.push_str(&format!(
            "BT /F3 8 Tf 1 0 0 1 {:.2} {:.2} Tm ({}) Tj ET\n",
            bar_x + mm_to_pt(12.0),
            bar_y - 8.0,
            escape_pdf_text(&item.code)
        ));

        curr_y -= row_h_pt;
    }

    // Pie de página
    s.push_str(&format!(
        "BT /F1 8 Tf 1 0 0 1 {:.2} {:.2} Tm (Pagina {} de {}) Tj ET\n",
        left_pt + width_pt - mm_to_pt(25.0),
        mm_to_pt(SHEET_MARGIN_MM),
        page_num,
        total_pages
    ));

    s
}

/// Genera el documento PDF completo de la hoja de códigos de caja.
pub fn generate_code_sheet_pdf(items: &[LabelItem], business_name: &str) -> Vec<u8> {
    let pages = paginate(items, SHEET_ROWS_PER_PAGE);
    let page_count = pages.len().max(1);

    let page_w_pt = mm_to_pt(LETTER_W_MM);
    let page_h_pt = mm_to_pt(LETTER_H_MM);

    let mut pdf = Vec::with_capacity(32 * 1024);
    let mut offsets = Vec::new();

    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    // Catalog
    offsets.push(pdf.len());
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    // Pages root
    offsets.push(pdf.len());
    let kids: Vec<String> = (0..page_count)
        .map(|i| format!("{} 0 R", 6 + i * 2))
        .collect();
    let pages_dict =
        format!(
        "2 0 obj\n<< /Type /Pages /Kids [{}] /Count {} /MediaBox [0 0 {:.2} {:.2}] >>\nendobj\n",
        kids.join(" "), page_count, page_w_pt, page_h_pt
    );
    pdf.extend_from_slice(pages_dict.as_bytes());

    // Fonts
    offsets.push(pdf.len());
    pdf.extend_from_slice(b"3 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>\nendobj\n");
    offsets.push(pdf.len());
    pdf.extend_from_slice(b"4 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>\nendobj\n");
    offsets.push(pdf.len());
    pdf.extend_from_slice(b"5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>\nendobj\n");

    for (i, page_items) in pages.iter().enumerate() {
        let page_obj_id = 6 + i * 2;
        let stream_obj_id = page_obj_id + 1;

        offsets.push(pdf.len());
        let page_entry = format!(
            "{} 0 obj\n<< /Type /Page /Parent 2 0 R /Contents {} 0 R /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R >> >> >>\nendobj\n",
            page_obj_id, stream_obj_id
        );
        pdf.extend_from_slice(page_entry.as_bytes());

        let stream_content = build_sheet_page(page_items, i + 1, page_count, business_name);
        offsets.push(pdf.len());
        let stream_entry = format!(
            "{} 0 obj\n<< /Length {} >>\nstream\n{}endstream\nendobj\n",
            stream_obj_id,
            stream_content.len(),
            stream_content
        );
        pdf.extend_from_slice(stream_entry.as_bytes());
    }

    let startxref = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes(),
    );
    for off in offsets {
        pdf.extend_from_slice(format!("{:010} 00000 n \n", off).as_bytes());
    }
    let trailer = format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
        page_count * 2 + 6,
        startxref
    );
    pdf.extend_from_slice(trailer.as_bytes());
    pdf
}
