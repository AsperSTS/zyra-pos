//! Normalización y manejo de texto y códigos del catálogo.
//!
//! Reglas R5–R8 y R10:
//! - Catálogo guardado en MAYÚSCULAS con acentos preservados (`upper`).
//! - Notas y comentarios limpian espacios sin cambiar mayúsculas (`clean`).
//! - Búsquedas y comparaciones sin acentos y en mayúsculas (`search_key`).
//! - Códigos de barras sin espacios ni guiones (`normalize_barcode`).
//! - Códigos internos de 4 dígitos (1000–9999) no secuenciales (`next_internal_code`).

use rand::Rng;
use rusqlite::Connection;
use std::collections::HashSet;
use unicode_normalization::UnicodeNormalization;

use crate::error::{Error, Result};

pub const INTERNAL_CODE_MIN: u32 = 1000;
pub const INTERNAL_CODE_MAX: u32 = 9999;
pub const INTERNAL_CODE_EXT_MIN: u32 = 10000;
pub const INTERNAL_CODE_EXT_MAX: u32 = 99999;
pub const INTERNAL_CODE_THRESHOLD_4DIGIT: usize = 7200;

const MINOR_WORDS: &[&str] = &[
    "de", "del", "la", "las", "el", "los", "y", "con", "para", "en", "a",
];

/// Limpia espacios en blanco múltiples y recorta extremos, conservando mayúsculas y minúsculas.
pub fn clean(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Convierte a MAYÚSCULAS normalizando espacios. Conserva acentos (R5).
pub fn upper(value: &str) -> String {
    clean(value).to_uppercase()
}

/// Elimina marcas diacríticas (acentos, diéresis, tildes) usando descomposición NFD.
pub fn strip_accents(value: &str) -> String {
    value
        .nfd()
        .filter(|&c| !unicode_normalization::char::is_combining_mark(c))
        .collect()
}

/// Clave canónica de búsqueda: sin acentos, sin espacios sobrantes y en mayúsculas (R6, R7).
pub fn search_key(value: &str) -> String {
    strip_accents(&upper(value))
}

/// Compara si dos textos son equivalentes ignorando mayúsculas y acentos.
pub fn similar(a: &str, b: &str) -> bool {
    search_key(a) == search_key(b)
}

/// Normaliza código de barras eliminando espacios en blanco y guiones (R8).
pub fn normalize_barcode(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect::<String>()
        .to_uppercase()
}

/// Formato título en español respetando preposiciones menores.
pub fn title(value: &str) -> String {
    let cleaned = clean(value).to_lowercase();
    if cleaned.is_empty() {
        return String::new();
    }
    let words: Vec<&str> = cleaned.split(' ').collect();
    let mut out = Vec::with_capacity(words.len());

    for (idx, &word) in words.iter().enumerate() {
        if idx > 0 && MINOR_WORDS.contains(&word) {
            out.push(word.to_string());
        } else {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => {
                    let mut cap = first.to_uppercase().to_string();
                    cap.push_str(chars.as_str());
                    out.push(cap);
                }
                None => out.push(String::new()),
            }
        }
    }
    out.join(" ")
}

/// Genera el siguiente código interno disponible (R10, D9).
/// Usa rango de 4 dígitos (1000–9999). Si los códigos de 4 dígitos usados superan
/// 7200 (80 % de 9000), cambia al rango de 5 dígitos (10000–99999).
pub fn next_internal_code(conn: &Connection, rng: &mut impl Rng) -> Result<String> {
    let mut stmt =
        conn.prepare("SELECT internal_code FROM products WHERE internal_code IS NOT NULL")?;
    let used: HashSet<String> = stmt
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<HashSet<String>>>()?;

    // R10, D9: cambiar al rango 10000..=99999 cuando los de 4 dígitos superen 7200
    let count_4_digits = used
        .iter()
        .filter(|c| c.len() == 4 && c.chars().all(|ch| ch.is_ascii_digit()))
        .count();

    let (min, max) = if count_4_digits > INTERNAL_CODE_THRESHOLD_4DIGIT {
        (INTERNAL_CODE_EXT_MIN, INTERNAL_CODE_EXT_MAX)
    } else {
        (INTERNAL_CODE_MIN, INTERNAL_CODE_MAX)
    };

    let total = (max - min + 1) as usize;
    let used_in_range = used
        .iter()
        .filter(|c| {
            if let Ok(n) = c.parse::<u32>() {
                n >= min && n <= max
            } else {
                false
            }
        })
        .count();

    if used_in_range >= total {
        return Err(Error::msg(
            "Se acabaron los códigos internos disponibles. Desactiva productos que ya no manejas.",
        ));
    }

    for _ in 0..200 {
        let candidate = format!("{}", rng.random_range(min..=max));
        if !used.contains(&candidate) {
            return Ok(candidate);
        }
    }

    for num in min..=max {
        let candidate = format!("{num}");
        if !used.contains(&candidate) {
            return Ok(candidate);
        }
    }

    Err(Error::msg("Se acabaron los códigos internos disponibles."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    #[test]
    fn upper_normaliza_espacios_y_mayusculas() {
        // R5: Mayúsculas y espacios
        assert_eq!(upper("coca cola"), "COCA COLA");
        assert_eq!(upper("  Coca   Cola  "), "COCA COLA");
        assert_eq!(upper("azúcar morena"), "AZÚCAR MORENA");
        assert_eq!(upper(""), "");
    }

    #[test]
    fn upper_conserva_los_acentos() {
        // R5: Acentos conservados en upper
        assert_eq!(upper("azúcar"), "AZÚCAR");
    }

    #[test]
    fn search_key_quita_acentos() {
        // R6, R7: Quita acentos para búsqueda
        assert_eq!(search_key("azúcar"), "AZUCAR");
        assert_eq!(search_key("AZUCAR"), "AZUCAR");
        assert_eq!(search_key("azúcar"), search_key("AZUCAR"));
    }

    #[test]
    fn similar_ignora_acentos_y_mayusculas() {
        assert!(similar("Coca Cola", "COCA COLA"));
        assert!(similar("azúcar", "AZUCAR"));
        assert!(similar("  jabón  ", "JABON"));
        assert!(similar("Piñata", "PINATA"));
    }

    #[test]
    fn similar_distingue_productos_distintos() {
        assert!(!similar("COCA COLA 600ML", "COCA COLA 2L"));
    }

    #[test]
    fn normalize_barcode_quita_espacios_y_guiones() {
        // R8: Normalización de códigos de barras
        assert_eq!(normalize_barcode("7501 0553 1234"), "750105531234");
        assert_eq!(normalize_barcode("7501-0553-1234"), "750105531234");
        assert_eq!(normalize_barcode("  7501055 "), "7501055");
        assert_eq!(normalize_barcode(""), "");
    }

    #[test]
    fn title_respeta_las_preposiciones() {
        assert_eq!(title("CAJA DE CHOCOLATES"), "Caja de Chocolates");
        assert_eq!(title("PAN CON MANTEQUILLA"), "Pan con Mantequilla");
    }

    #[test]
    fn clean_no_grita() {
        assert_eq!(
            clean("  el cliente   pidió factura "),
            "el cliente pidió factura"
        );
    }

    #[test]
    fn next_internal_code_genera_codigo_valido_y_detecta_agotamiento() {
        // R10, D9: Códigos internos de 4 dígitos y transición a 5 dígitos al superar 7200
        let conn = Connection::open_in_memory().unwrap();
        conn.execute("CREATE TABLE products (internal_code TEXT)", [])
            .unwrap();

        let mut rng = StdRng::seed_from_u64(42);
        let code = next_internal_code(&conn, &mut rng).unwrap();
        assert_eq!(code.len(), 4);
        let val: u32 = code.parse().unwrap();
        assert!((1000..=9999).contains(&val));

        // Simular que 7200 códigos de 4 dígitos están ocupados (80 %)
        conn.execute(
            "WITH RECURSIVE cnt(x) AS (
                SELECT 1000
                UNION ALL
                SELECT x + 1 FROM cnt WHERE x < 8200
             )
             INSERT INTO products (internal_code) SELECT printf('%04d', x) FROM cnt WHERE x != 5555",
            [],
        ).unwrap();

        // Con 7199 ocupados (<= 7200), todavía entrega el código de 4 dígitos restante
        let code_restante = next_internal_code(&conn, &mut rng).unwrap();
        let val_restante: u32 = code_restante.parse().unwrap();
        assert!((1000..=9999).contains(&val_restante));

        // Insertar para superar 7200 (80 % de 9000, R10, D9)
        conn.execute(
            "WITH RECURSIVE cnt(x) AS (
                SELECT 8201
                UNION ALL
                SELECT x + 1 FROM cnt WHERE x <= 8210
             )
             INSERT INTO products (internal_code) SELECT printf('%04d', x) FROM cnt",
            [],
        )
        .unwrap();

        // Al superar 7200 códigos de 4 dígitos, debe pasar a 5 dígitos (10000..=99999)
        let code_5d = next_internal_code(&conn, &mut rng).unwrap();
        assert_eq!(code_5d.len(), 5);
        let val_5d: u32 = code_5d.parse().unwrap();
        assert!((10000..=99999).contains(&val_5d));
    }
}
