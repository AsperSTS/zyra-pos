//! Plantillas geométricas y paginación para hojas de etiquetas (T7.4).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub const MAX_COPIES: usize = 200;
pub const LETTER_W_MM: f64 = 215.9;
pub const LETTER_H_MM: f64 = 279.4;
pub const A4_W_MM: f64 = 210.0;
pub const A4_H_MM: f64 = 297.0;

/// Datos individuales de una etiqueta para producto o código personalizado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct LabelItem {
    pub code: String,
    pub name: String,
    pub price_cents: i64,
    #[serde(default)]
    pub is_qr: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct GenerateLabelsInput {
    pub product_ids: Vec<String>,
    pub copies: usize,
    pub layout_key: String,
    pub show_price: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct GeneratedPdfResult {
    pub base64: String,
    pub filename: String,
    pub summary: String,
}

/// Definición física de una hoja o rollo de etiquetas adhesivas. Medidas en milímetros.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct LabelLayout {
    pub key: String,
    pub name: String,
    pub page_width_mm: f64,
    pub page_height_mm: f64,
    pub columns: usize,
    pub rows: usize,
    pub label_width_mm: f64,
    pub label_height_mm: f64,
    pub margin_left_mm: f64,
    pub margin_top_mm: f64,
    pub gap_x_mm: f64,
    pub gap_y_mm: f64,
}

impl LabelLayout {
    pub fn per_page(&self) -> usize {
        self.columns * self.rows
    }

    /// Retorna la coordenada (x, y) en milímetros de la esquina superior izquierda de la etiqueta en la página.
    pub fn position(&self, index: usize) -> (f64, f64) {
        let col = index % self.columns;
        let row = index / self.columns;
        let x = self.margin_left_mm + (col as f64) * (self.label_width_mm + self.gap_x_mm);
        let y = self.margin_top_mm + (row as f64) * (self.label_height_mm + self.gap_y_mm);
        (x, y)
    }

    /// Valida que la cuadrícula completa de etiquetas quepa dentro de los límites de la página.
    pub fn fits(&self) -> bool {
        let right = self.margin_left_mm
            + (self.columns as f64) * self.label_width_mm
            + ((self.columns.saturating_sub(1)) as f64) * self.gap_x_mm;
        let bottom = self.margin_top_mm
            + (self.rows as f64) * self.label_height_mm
            + ((self.rows.saturating_sub(1)) as f64) * self.gap_y_mm;
        right <= self.page_width_mm + 0.1 && bottom <= self.page_height_mm + 0.1
    }
}

/// Plantilla Avery 5160 / estándar carta de 30 etiquetas (3 columnas × 10 filas).
pub fn layout_carta_30() -> LabelLayout {
    LabelLayout {
        key: "carta30".to_string(),
        name: "Carta · 30 por hoja (6.7 × 2.5 cm)".to_string(),
        page_width_mm: LETTER_W_MM,
        page_height_mm: LETTER_H_MM,
        columns: 3,
        rows: 10,
        label_width_mm: 66.7,
        label_height_mm: 25.4,
        margin_left_mm: 4.8,
        margin_top_mm: 12.7,
        gap_x_mm: 3.2,
        gap_y_mm: 0.0,
    }
}

/// Plantilla estándar carta de 48 etiquetas chicas (4 columnas × 12 filas).
pub fn layout_carta_48() -> LabelLayout {
    LabelLayout {
        key: "carta48".to_string(),
        name: "Carta · 48 por hoja (4.8 × 2.1 cm)".to_string(),
        page_width_mm: LETTER_W_MM,
        page_height_mm: LETTER_H_MM,
        columns: 4,
        rows: 12,
        label_width_mm: 48.5,
        label_height_mm: 21.2,
        margin_left_mm: 7.0,
        margin_top_mm: 12.5,
        gap_x_mm: 2.5,
        gap_y_mm: 0.0,
    }
}

/// Plantilla A4 de 65 etiquetas (5 columnas × 13 filas).
pub fn layout_a4_65() -> LabelLayout {
    LabelLayout {
        key: "a4_65".to_string(),
        name: "A4 · 65 por hoja (3.8 × 2.1 cm)".to_string(),
        page_width_mm: A4_W_MM,
        page_height_mm: A4_H_MM,
        columns: 5,
        rows: 13,
        label_width_mm: 38.1,
        label_height_mm: 21.2,
        margin_left_mm: 4.7,
        margin_top_mm: 10.7,
        gap_x_mm: 2.5,
        gap_y_mm: 0.0,
    }
}

/// Plantilla para rollo térmico continuo (1 etiqueta por página de 50 × 25 mm).
pub fn layout_rollo_50x25() -> LabelLayout {
    LabelLayout {
        key: "rollo50x25".to_string(),
        name: "Rollo térmico · 5 × 2.5 cm".to_string(),
        page_width_mm: 50.0,
        page_height_mm: 25.0,
        columns: 1,
        rows: 1,
        label_width_mm: 50.0,
        label_height_mm: 25.0,
        margin_left_mm: 0.0,
        margin_top_mm: 0.0,
        gap_x_mm: 0.0,
        gap_y_mm: 0.0,
    }
}

/// Obtiene el catálogo de plantillas soportadas indexado por clave.
pub fn get_available_layouts() -> Vec<LabelLayout> {
    vec![
        layout_carta_30(),
        layout_carta_48(),
        layout_a4_65(),
        layout_rollo_50x25(),
    ]
}

/// Busca una plantilla por su identificador clave.
pub fn find_layout(key: &str) -> Option<LabelLayout> {
    match key {
        "carta30" => Some(layout_carta_30()),
        "carta48" => Some(layout_carta_48()),
        "a4_65" => Some(layout_a4_65()),
        "rollo50x25" => Some(layout_rollo_50x25()),
        _ => None,
    }
}

/// Divide una lista de elementos en grupos del tamaño `per_page`.
pub fn paginate<T: Clone>(items: &[T], per_page: usize) -> Vec<Vec<T>> {
    if per_page == 0 || items.is_empty() {
        return Vec::new();
    }
    items.chunks(per_page).map(|c| c.to_vec()).collect()
}

/// Genera el texto resumen tipo `12 productos · 36 etiquetas · 2 hojas`.
pub fn summary(items: &[LabelItem], layout: Option<&LabelLayout>) -> String {
    let mut unique_codes = std::collections::HashSet::new();
    for it in items {
        unique_codes.insert(&it.code);
    }
    let prod_count = unique_codes.len();
    let label_count = items.len();

    let per_page = match layout {
        Some(l) => l.per_page(),
        None => 12, // Hoja de códigos para la caja
    };

    let page_count = if label_count == 0 {
        0
    } else {
        label_count.div_ceil(per_page)
    };

    let p_txt = if prod_count == 1 {
        "producto"
    } else {
        "productos"
    };
    let e_txt = if label_count == 1 {
        "etiqueta"
    } else {
        "etiquetas"
    };
    let h_txt = if page_count == 1 { "hoja" } else { "hojas" };

    if let Some(l) = layout {
        if l.per_page() == 1 {
            return format!("{} {} · {} {}", prod_count, p_txt, label_count, e_txt);
        }
        format!(
            "{} {} · {} {} · {} {}",
            prod_count, p_txt, label_count, e_txt, page_count, h_txt
        )
    } else {
        format!("{} {} · {} {}", prod_count, p_txt, page_count, h_txt)
    }
}
