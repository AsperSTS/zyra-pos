//! Generador vectorial puro de documentos PDF para etiquetas adhesivas (T7.4).
//!
//! Genera PDF 1.4 estándar sin librerías externas ni código inseguro. Dibuja
//! barras de Code 128 con rectángulos vectoriales exactos (`re f`) para que
//! lectores físicos (como el Lozayi de la tienda) lean con 100 % de efectividad.

use crate::barcode::code128::{self, QUIET_ZONE};
use crate::labels::layout::{paginate, LabelItem, LabelLayout};

/// Convierte milímetros a puntos tipográficos (1 pulgada = 25.4 mm = 72 pt).
pub fn mm_to_pt(mm: f64) -> f64 {
    mm * 72.0 / 25.4
}

/// Escapa caracteres para cadenas de texto literales en PDF con WinAnsiEncoding.
pub fn escape_pdf_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for ch in text.chars() {
        match ch {
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\\' => out.push_str("\\\\"),
            'á' => out.push_str("\\341"),
            'é' => out.push_str("\\351"),
            'í' => out.push_str("\\355"),
            'ó' => out.push_str("\\363"),
            'ú' => out.push_str("\\372"),
            'Á' => out.push_str("\\301"),
            'É' => out.push_str("\\311"),
            'Í' => out.push_str("\\315"),
            'Ó' => out.push_str("\\323"),
            'Ú' => out.push_str("\\332"),
            'ñ' => out.push_str("\\361"),
            'Ñ' => out.push_str("\\321"),
            'ü' => out.push_str("\\374"),
            'Ü' => out.push_str("\\334"),
            '¿' => out.push_str("\\277"),
            '¡' => out.push_str("\\241"),
            c if (32..=126).contains(&(c as u32)) => out.push(c),
            _ => out.push('?'),
        }
    }
    out
}

/// Dibuja el código de barras Code 128 como rectángulos vectoriales en el stream.
fn render_barcode_vector(stream: &mut String, code: &str, x: f64, y: f64, max_w: f64, h: f64) {
    let modules = match code128::modules(code) {
        Ok(m) => m,
        Err(_) => return,
    };
    let total_mods = modules.iter().map(|&w| w as usize).sum::<usize>() + 2 * QUIET_ZONE;
    if total_mods == 0 {
        return;
    }

    let mod_pt = (max_w / total_mods as f64).min(1.15);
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

/// Dibuja un código QR como rectángulos vectoriales en el stream.
fn render_qr_vector(stream: &mut String, text: &str, x: f64, y: f64, max_w: f64, h: f64) {
    let code = match qrcode::QrCode::new(text.as_bytes()) {
        Ok(c) => c,
        Err(_) => return,
    };
    let matrix = code.to_colors();
    let qr_w = code.width();
    let cell_size = (h / qr_w as f64).min(max_w / qr_w as f64);
    let start_x = x + (max_w - (qr_w as f64) * cell_size) / 2.0;

    for row in 0..qr_w {
        for col in 0..qr_w {
            let is_dark = matches!(matrix.get(row * qr_w + col), Some(qrcode::Color::Dark));
            if is_dark {
                let cell_x = start_x + (col as f64) * cell_size;
                let cell_y = y + ((qr_w - 1 - row) as f64) * cell_size;
                stream.push_str(&format!(
                    "{:.2} {:.2} {:.2} {:.2} re f\n",
                    cell_x, cell_y, cell_size, cell_size
                ));
            }
        }
    }
}

/// Dibuja una etiqueta individual en el stream de la página.
fn render_single_label(
    stream: &mut String,
    item: &LabelItem,
    x_pt: f64,
    y_pt: f64,
    w_pt: f64,
    h_pt: f64,
    show_price: bool,
) {
    let pad_pt = mm_to_pt(1.8);
    let inner_w = w_pt - (2.0 * pad_pt);
    let inner_h = h_pt - (2.0 * pad_pt);

    let name_font_size = if h_pt < 65.0 { 6.5 } else { 8.0 };
    let name_y = y_pt + inner_h - name_font_size;
    let safe_name: String = item.name.chars().take(24).collect();

    stream.push_str(&format!(
        "BT /F2 {:.1} Tf 1 0 0 1 {:.2} {:.2} Tm ({}) Tj ET\n",
        name_font_size,
        x_pt + pad_pt,
        name_y,
        escape_pdf_text(&safe_name)
    ));

    let footer_h = if h_pt < 65.0 { 8.0 } else { 10.0 };
    let bar_y = y_pt + pad_pt + footer_h + 1.0;
    let bar_h = (name_y - bar_y - 2.0).max(12.0);

    if item.is_qr {
        render_qr_vector(stream, &item.code, x_pt + pad_pt, bar_y, inner_w, bar_h);
    } else {
        render_barcode_vector(stream, &item.code, x_pt + pad_pt, bar_y, inner_w, bar_h);
    }

    let code_font_size = if h_pt < 65.0 { 6.0 } else { 7.5 };
    let footer_y = y_pt + pad_pt + 1.5;
    stream.push_str(&format!(
        "BT /F3 {:.1} Tf 1 0 0 1 {:.2} {:.2} Tm ({}) Tj ET\n",
        code_font_size,
        x_pt + pad_pt,
        footer_y,
        escape_pdf_text(&item.code)
    ));

    if show_price {
        let price_str = format!("${:.2}", (item.price_cents as f64) / 100.0);
        let price_x = x_pt + inner_w - mm_to_pt(12.0);
        stream.push_str(&format!(
            "BT /F2 {:.1} Tf 1 0 0 1 {:.2} {:.2} Tm ({}) Tj ET\n",
            name_font_size,
            price_x,
            footer_y,
            escape_pdf_text(&price_str)
        ));
    }
}

/// Genera el contenido de una página completa con sus etiquetas ubicadas.
fn build_page_stream(page_items: &[LabelItem], layout: &LabelLayout, show_price: bool) -> String {
    let mut s = String::with_capacity(page_items.len() * 512);
    s.push_str("0 0 0 rg\n"); // Tinta negra pura

    for (idx, item) in page_items.iter().enumerate() {
        let (x_mm, y_mm) = layout.position(idx);
        let x_pt = mm_to_pt(x_mm);
        let y_pt = mm_to_pt(layout.page_height_mm - y_mm - layout.label_height_mm);
        let w_pt = mm_to_pt(layout.label_width_mm);
        let h_pt = mm_to_pt(layout.label_height_mm);

        render_single_label(&mut s, item, x_pt, y_pt, w_pt, h_pt, show_price);
    }
    s
}

/// Objetos de la página `i` (la página y su flujo de contenido); guarda dónde empieza cada uno.
fn push_page(pdf: &mut Vec<u8>, offsets: &mut Vec<usize>, i: usize, stream_content: &str) {
    let page_obj_id = 6 + i * 2;
    let stream_obj_id = page_obj_id + 1;

    offsets.push(pdf.len());
    let page_entry = format!(
        "{} 0 obj\n<< /Type /Page /Parent 2 0 R /Contents {} 0 R /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R >> >> >>\nendobj\n",
        page_obj_id, stream_obj_id
    );
    pdf.extend_from_slice(page_entry.as_bytes());

    offsets.push(pdf.len());
    let stream_entry = format!(
        "{} 0 obj\n<< /Length {} >>\nstream\n{}endstream\nendobj\n",
        stream_obj_id,
        stream_content.len(),
        stream_content
    );
    pdf.extend_from_slice(stream_entry.as_bytes());
}

/// Tabla de referencias cruzadas y cierre del documento.
fn finish_pdf(mut pdf: Vec<u8>, offsets: &[usize], page_count: usize) -> Vec<u8> {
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

/// Arma el documento PDF (catálogo, fuentes F1-F3, una página y su contenido por cada flujo)
/// y devuelve sus bytes. Lo comparten las etiquetas y la hoja de códigos.
pub(crate) fn assemble_pdf(page_w_pt: f64, page_h_pt: f64, streams: &[String]) -> Vec<u8> {
    let page_count = streams.len().max(1);
    let mut pdf = Vec::with_capacity(32 * 1024);
    let mut offsets = Vec::new();

    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    // Obj 1: Catalog
    offsets.push(pdf.len());
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    // Obj 2: Pages root
    offsets.push(pdf.len());
    let kids: Vec<String> = (0..page_count)
        .map(|i| format!("{} 0 R", 6 + i * 2))
        .collect();
    let pages_dict = format!(
        "2 0 obj\n<< /Type /Pages /Kids [{}] /Count {} /MediaBox [0 0 {:.2} {:.2}] >>\nendobj\n",
        kids.join(" "),
        page_count,
        page_w_pt,
        page_h_pt
    );
    pdf.extend_from_slice(pages_dict.as_bytes());

    // Fuentes: F1 (Helvetica), F2 (Helvetica-Bold), F3 (Courier)
    for (id, name) in [(3, "Helvetica"), (4, "Helvetica-Bold"), (5, "Courier")] {
        offsets.push(pdf.len());
        let font = format!(
            "{id} 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding >>\nendobj\n"
        );
        pdf.extend_from_slice(font.as_bytes());
    }

    for (i, stream_content) in streams.iter().enumerate() {
        push_page(&mut pdf, &mut offsets, i, stream_content);
    }

    finish_pdf(pdf, &offsets, page_count)
}

/// Genera el documento PDF completo en memoria y retorna sus bytes.
pub fn generate_labels_pdf(items: &[LabelItem], layout: &LabelLayout, show_price: bool) -> Vec<u8> {
    let pages = paginate(items, layout.per_page());
    let streams: Vec<String> = pages
        .iter()
        .map(|page_items| build_page_stream(page_items, layout, show_price))
        .collect();
    assemble_pdf(
        mm_to_pt(layout.page_width_mm),
        mm_to_pt(layout.page_height_mm),
        &streams,
    )
}
