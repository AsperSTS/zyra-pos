//! Utilidades de formato de columnas y ancho de papel para tickets térmicos (T7.3).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Ancho de papel térmico estándar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PaperWidth {
    /// 58 mm: 32 columnas de caracteres estándar (fuente A).
    #[default]
    #[serde(rename = "58mm")]
    Width58mm,
    /// 80 mm: 48 columnas de caracteres estándar (fuente A).
    #[serde(rename = "80mm")]
    Width80mm,
}

impl PaperWidth {
    /// Número de caracteres que caben en una línea de ancho completo.
    pub fn columns(&self) -> usize {
        match self {
            Self::Width58mm => 32,
            Self::Width80mm => 48,
        }
    }
}

/// Genera una línea divisoria repetitiva (p. ej. `--------------------------------`).
pub fn divider(ch: char, width: usize) -> String {
    std::iter::repeat_n(ch, width).collect()
}

/// Centra un texto rellenando con espacios a los extremos.
pub fn center_text(text: &str, width: usize) -> String {
    let text_len = text.chars().count();
    if text_len >= width {
        return text.to_string();
    }
    let total_padding = width - text_len;
    let left_pad = total_padding / 2;
    let right_pad = total_padding - left_pad;
    format!("{}{}{}", " ".repeat(left_pad), text, " ".repeat(right_pad))
}

/// Alinea dos textos a los extremos: izquierdo a la izquierda, derecho a la derecha.
pub fn two_columns(left: &str, right: &str, width: usize) -> String {
    let left_len = left.chars().count();
    let right_len = right.chars().count();

    if left_len + right_len >= width {
        let max_left = width.saturating_sub(right_len + 1);
        let truncated_left: String = left.chars().take(max_left).collect();
        let spaces = width.saturating_sub(truncated_left.chars().count() + right_len);
        return format!("{}{}{}", truncated_left, " ".repeat(spaces), right);
    }

    let spaces = width - (left_len + right_len);
    format!("{}{}{}", left, " ".repeat(spaces), right)
}

/// Divide un texto en fragmentos respetando palabras si es posible.
pub fn wrap_words(text: &str, max_len: usize) -> Vec<String> {
    if text.is_empty() || max_len == 0 {
        return vec![String::new()];
    }

    let mut lines = Vec::new();
    let mut current = String::new();

    for word in text.split_whitespace() {
        let word_len = word.chars().count();
        if current.is_empty() {
            if word_len <= max_len {
                current.push_str(word);
            } else {
                // Si la palabra sola supera el máximo, se parte
                let mut chars = word.chars();
                while chars.clone().count() > 0 {
                    let chunk: String = chars.by_ref().take(max_len).collect();
                    lines.push(chunk);
                }
            }
        } else if current.chars().count() + 1 + word_len <= max_len {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(current);
            current = String::new();
            if word_len <= max_len {
                current.push_str(word);
            } else {
                let mut chars = word.chars();
                while chars.clone().count() > 0 {
                    let chunk: String = chars.by_ref().take(max_len).collect();
                    if chars.clone().count() == 0 {
                        current = chunk;
                    } else {
                        lines.push(chunk);
                    }
                }
            }
        }
    }

    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// Formatea una línea de artículo en 3 columnas: [Cantidad] [Descripción] [Importe].
pub fn three_columns(qty: &str, name: &str, total: &str, width: usize) -> Vec<String> {
    let qty_col_w = if width <= 32 { 5 } else { 6 };
    let total_col_w = if width <= 32 { 9 } else { 11 };
    let desc_w = width.saturating_sub(qty_col_w + total_col_w);

    let wrapped_desc = wrap_words(name, desc_w);
    let mut result = Vec::new();

    for (idx, desc_line) in wrapped_desc.iter().enumerate() {
        if idx == 0 {
            let left = format!("{:<w$}", qty, w = qty_col_w);
            let mid = format!("{:<w$}", desc_line, w = desc_w);
            let right = format!("{:>w$}", total, w = total_col_w);
            result.push(format!("{}{}{}", left, mid, right));
        } else {
            let indent = " ".repeat(qty_col_w);
            let mid = format!("{:<w$}", desc_line, w = desc_w);
            result.push(format!("{}{}", indent, mid));
        }
    }

    if result.is_empty() {
        result.push(two_columns(qty, total, width));
    }
    result
}
