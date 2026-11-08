//! Implementación pura del código de barras Code 128 (T7.4).
//!
//! Portado desde `zyra.core.code128`. Admite subconjunto B (ASCII 32–126) y
//! subconjunto C (numérico de doble densidad para códigos internos y EAN-13).

use thiserror::Error;

/// Anchos en módulos de barra/espacio para cada símbolo (0–106).
pub const PATTERNS: [&str; 107] = [
    "212222", "222122", "222221", "121223", "121322", "131222", "122213", "122312", "132212",
    "221213", "221312", "231212", "112232", "122132", "122231", "113222", "123122", "123221",
    "223211", "221132", "221231", "213212", "223112", "312131", "311222", "321122", "321221",
    "312212", "322112", "322211", "212123", "212321", "232121", "111323", "131123", "131321",
    "112313", "132113", "132311", "211313", "231113", "231311", "112133", "112331", "132131",
    "113123", "113321", "133121", "313121", "211331", "231131", "213113", "213311", "213131",
    "311123", "311321", "331121", "312113", "312311", "332111", "314111", "221411", "431111",
    "111224", "111422", "121124", "121421", "141122", "141221", "112214", "112412", "122114",
    "122411", "142112", "142211", "241211", "221114", "413111", "241112", "134111", "111242",
    "121142", "121241", "114212", "124112", "124211", "411212", "421112", "421211", "212141",
    "214121", "412121", "111143", "111341", "131141", "114113", "114311", "411113", "411311",
    "113141", "114131", "311141", "411131", "211412", "211214", "211232", "2331112",
];

pub const CODE_B: u8 = 100;
pub const START_B: u8 = 104;
pub const START_C: u8 = 105;
pub const STOP: u8 = 106;
pub const QUIET_ZONE: usize = 10;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum BarcodeError {
    #[error("No hay nada que codificar")]
    Empty,
    #[error("El texto '{0}' contiene caracteres fuera del rango ASCII imprimible de Code 128")]
    InvalidCharacters(String),
}

/// Codifica texto numérico en subconjunto C con fallback a B para dígito impar final.
fn encode_digits(digits: &str) -> Vec<u8> {
    let mut values = vec![START_C];
    let bytes = digits.as_bytes();
    let even_len = bytes.len() - (bytes.len() % 2);

    let mut i = 0;
    while i < even_len {
        let high = bytes.get(i).copied().unwrap_or(b'0').saturating_sub(b'0');
        let low = bytes
            .get(i + 1)
            .copied()
            .unwrap_or(b'0')
            .saturating_sub(b'0');
        values.push(high * 10 + low);
        i += 2;
    }

    if even_len < bytes.len() {
        if let Some(&last) = bytes.get(even_len) {
            values.push(CODE_B);
            values.push(last.saturating_sub(32));
        }
    }
    values
}

/// Convierte texto en valores de símbolo de Code 128 con arranque, verificador y paro.
pub fn encode(text: &str) -> Result<Vec<u8>, BarcodeError> {
    if text.is_empty() {
        return Err(BarcodeError::Empty);
    }
    if text.chars().any(|c| !(32..=126).contains(&(c as u32))) {
        return Err(BarcodeError::InvalidCharacters(text.to_string()));
    }

    let is_numeric = text.len() >= 2 && text.chars().all(|c| c.is_ascii_digit());
    let mut values = if is_numeric {
        encode_digits(text)
    } else {
        let mut v = Vec::with_capacity(text.len() + 3);
        v.push(START_B);
        for byte in text.bytes() {
            v.push(byte.saturating_sub(32));
        }
        v
    };

    let start_val = values.first().copied().unwrap_or(START_B) as usize;
    let sum: usize = values
        .iter()
        .skip(1)
        .enumerate()
        .map(|(pos, &val)| (pos + 1) * (val as usize))
        .sum();
    let checksum = ((start_val + sum) % 103) as u8;

    values.push(checksum);
    values.push(STOP);
    Ok(values)
}

/// Genera la secuencia alternada de anchos de módulos (barra, espacio, barra...).
pub fn modules(text: &str) -> Result<Vec<u8>, BarcodeError> {
    let values = encode(text)?;
    let mut widths = Vec::with_capacity(values.len() * 6);
    for val in values {
        if let Some(&pat) = PATTERNS.get(val as usize) {
            for digit in pat.bytes() {
                widths.push(digit.saturating_sub(b'0'));
            }
        }
    }
    Ok(widths)
}

/// Retorna el ancho total en módulos incluyendo la zona en blanco lateral.
pub fn total_modules(text: &str, quiet_zone: usize) -> Result<usize, BarcodeError> {
    let m = modules(text)?;
    let sum: usize = m.iter().map(|&w| w as usize).sum();
    Ok(sum + 2 * quiet_zone)
}
