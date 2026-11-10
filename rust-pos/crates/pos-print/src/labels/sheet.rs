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

/// Una línea de texto del PDF: fuente (`F1` normal, `F2` negrita, `F3` monoespaciada), tamaño y posición.
fn text_at(font: &str, size: u32, x: f64, y: f64, text: &str) -> String {
    format!(
        "BT /{font} {size} Tf 1 0 0 1 {x:.2} {y:.2} Tm ({}) Tj ET\n",
        escape_pdf_text(text)
    )
}

/// Medidas de la hoja en puntos: margen izquierdo, ancho útil y borde superior.
struct SheetBox {
    left: f64,
    width: f64,
    top: f64,
}

impl SheetBox {
    fn letter() -> Self {
        Self {
            left: mm_to_pt(SHEET_MARGIN_MM),
            width: mm_to_pt(LETTER_W_MM - 2.0 * SHEET_MARGIN_MM),
            top: mm_to_pt(LETTER_H_MM - SHEET_MARGIN_MM),
        }
    }
}

/// Nombre del negocio, título de la hoja e instrucción.
fn sheet_header(s: &mut String, b: &SheetBox, business_name: &str) {
    s.push_str(&text_at("F2", 15, b.left, b.top - 14.0, business_name));
    s.push_str(&text_at(
        "F2",
        11,
        b.left + b.width - mm_to_pt(35.0),
        b.top - 14.0,
        "Hoja de códigos",
    ));
    s.push_str(&text_at(
        "F1",
        9,
        b.left,
        b.top - 28.0,
        "Escanee desde aquí los productos que no traen código de barras.",
    ));
}

/// Un renglón: línea divisoria, nombre, precio y código, y el código de barras con su número.
fn sheet_row(s: &mut String, b: &SheetBox, item: &LabelItem, y: f64, row_h: f64) {
    let bar_w = mm_to_pt(52.0);
    s.push_str(&format!(
        "0.75 0.75 0.75 RG 0.5 w {:.2} {:.2} m {:.2} {:.2} l S 0 0 0 rg\n",
        b.left,
        y,
        b.left + b.width,
        y
    ));

    let text_y = y - 14.0;
    let safe_name: String = item.name.chars().take(32).collect();
    s.push_str(&text_at("F2", 11, b.left, text_y, &safe_name));

    let price = format!("${:.2}", (item.price_cents as f64) / 100.0);
    let line = format!("{price}  |  Código {}", item.code);
    s.push_str(&text_at("F2", 10, b.left, text_y - 14.0, &line));

    let bar_x = b.left + b.width - bar_w;
    let bar_y = y - row_h + 12.0;
    render_sheet_barcode(s, &item.code, bar_x, bar_y, bar_w, row_h - 20.0);
    s.push_str(&text_at(
        "F3",
        8,
        bar_x + mm_to_pt(12.0),
        bar_y - 8.0,
        &item.code,
    ));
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
    let b = SheetBox::letter();
    sheet_header(&mut s, &b, business_name);

    let usable_h_mm = LETTER_H_MM - 2.0 * SHEET_MARGIN_MM - SHEET_HEADER_MM - SHEET_FOOTER_MM;
    let row_h = mm_to_pt(usable_h_mm / SHEET_ROWS_PER_PAGE as f64);
    let mut y = b.top - mm_to_pt(SHEET_HEADER_MM);
    for item in page_items {
        sheet_row(&mut s, &b, item, y, row_h);
        y -= row_h;
    }

    s.push_str(&text_at(
        "F1",
        8,
        b.left + b.width - mm_to_pt(25.0),
        mm_to_pt(SHEET_MARGIN_MM),
        &format!("Página {page_num} de {total_pages}"),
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
