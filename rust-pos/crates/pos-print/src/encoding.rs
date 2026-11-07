//! Transcodificación de caracteres para impresoras térmicas ESC/POS (T7.3).

/// Páginas de códigos estándar en impresoras térmicas ESC/POS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CodePage {
    /// PC850: Multilingüe Latin I (estándar común en México/Latinoamérica).
    #[default]
    Pc850,
    /// CP437: OEM estándar (USA / Europa).
    Cp437,
    /// ASCII limpio (7 bits): reemplaza acentos y caracteres especiales por ASCII básico.
    Ascii,
}

impl CodePage {
    /// Comando ESC/POS `ESC t n` para seleccionar la tabla de caracteres.
    pub fn select_command(&self) -> Option<[u8; 3]> {
        match self {
            Self::Pc850 => Some([0x1B, 0x74, 2]),
            Self::Cp437 => Some([0x1B, 0x74, 0]),
            Self::Ascii => None,
        }
    }
}

/// Codifica un carácter Unicode al byte correspondiente según la página de códigos.
fn encode_char(ch: char, page: CodePage) -> u8 {
    if ch.is_ascii() {
        return ch as u8;
    }
    match page {
        CodePage::Pc850 => encode_char_pc850(ch),
        CodePage::Cp437 => encode_char_cp437(ch),
        CodePage::Ascii => encode_char_ascii(ch),
    }
}

/// Mapea caracteres comunes en español a PC850.
fn encode_char_pc850(ch: char) -> u8 {
    match ch {
        'á' => 0xA0,
        'é' => 0x82,
        'í' => 0xA1,
        'ó' => 0xA2,
        'ú' => 0xA3,
        'Á' => 0xB5,
        'É' => 0x90,
        'Í' => 0xD6,
        'Ó' => 0xE0,
        'Ú' => 0xE9,
        'ñ' => 0xA4,
        'Ñ' => 0xA5,
        'ü' => 0x81,
        'Ü' => 0x9A,
        '¿' => 0xA8,
        '¡' => 0xAD,
        'º' => 0xA7,
        'ª' => 0xA6,
        _ => encode_char_ascii(ch),
    }
}

/// Mapea caracteres comunes en español a CP437.
fn encode_char_cp437(ch: char) -> u8 {
    match ch {
        'á' => 0xA0,
        'é' => 0x82,
        'í' => 0xA1,
        'ó' => 0xA2,
        'ú' => 0xA3,
        'ñ' => 0xA4,
        'Ñ' => 0xA5,
        'ü' => 0x81,
        'Ü' => 0x9A,
        '¿' => 0xA8,
        '¡' => 0xAD,
        _ => encode_char_ascii(ch),
    }
}

/// Mapea caracteres con acento o eñes a su equivalente ASCII limpio.
fn encode_char_ascii(ch: char) -> u8 {
    match ch {
        'á' | 'à' | 'ä' | 'â' | 'Á' | 'À' | 'Ä' | 'Â' => b'a',
        'é' | 'è' | 'ë' | 'ê' | 'É' | 'È' | 'Ë' | 'Ê' => b'e',
        'í' | 'ì' | 'ï' | 'î' | 'Í' | 'Ì' | 'Ï' | 'Î' => b'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'Ó' | 'Ò' | 'Ö' | 'Ô' => b'o',
        'ú' | 'ù' | 'ü' | 'û' | 'Ú' | 'Ù' | 'Ü' | 'Û' => b'u',
        'ñ' | 'Ñ' => b'n',
        '¿' | '¡' => b' ',
        _ => b'?',
    }
}

/// Convierte una cadena de texto a bytes según la página de códigos elegida.
pub fn encode_text(text: &str, page: CodePage) -> Vec<u8> {
    text.chars().map(|ch| encode_char(ch, page)).collect()
}
