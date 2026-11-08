//! Generador y validador de códigos EAN-13 internos con prefijo 2 (T7.4, R9).
//!
//! En el estándar internacional GS1, los prefijos que inician con '2' (20–29)
//! están reservados para uso interno restringido dentro de la tienda.

use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum Ean13Error {
    #[error("Se requieren exactamente 12 dígitos para calcular el dígito verificador")]
    InvalidLength12,
    #[error("Se requieren exactamente 13 dígitos para verificar un código EAN-13")]
    InvalidLength13,
    #[error("El código solo debe contener dígitos numéricos: '{0}'")]
    NonNumeric(String),
    #[error("El código interno '{0}' excede la capacidad máxima de 11 dígitos")]
    CodeTooLong(String),
}

/// Calcula el dígito verificador estándar GS1 módulo 10 para una cadena de 12 dígitos.
pub fn calculate_check_digit(digits12: &str) -> Result<u8, Ean13Error> {
    if digits12.len() != 12 {
        return Err(Ean13Error::InvalidLength12);
    }
    if !digits12.chars().all(|c| c.is_ascii_digit()) {
        return Err(Ean13Error::NonNumeric(digits12.to_string()));
    }

    let mut sum_odd = 0;
    let mut sum_even = 0;

    for (pos, b) in digits12.bytes().enumerate() {
        let val = (b - b'0') as u32;
        if pos % 2 == 0 {
            sum_odd += val;
        } else {
            sum_even += val;
        }
    }

    let total = sum_odd + (sum_even * 3);
    let check = (10 - (total % 10)) % 10;
    Ok(check as u8)
}

/// Verifica si un código de 13 dígitos cumple con la suma de verificación GS1.
pub fn verify(ean13: &str) -> bool {
    if ean13.len() != 13 || !ean13.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let (head, tail) = ean13.split_at(12);
    let expected_check = match calculate_check_digit(head) {
        Ok(c) => c,
        Err(_) => return false,
    };
    let actual_check = tail.as_bytes().first().copied().unwrap_or(b'0') - b'0';
    actual_check == expected_check
}

/// Genera un código EAN-13 interno con prefijo 2 a partir de un código numérico interno.
///
/// Ejemplo: `5507` -> `200000005507` (12 dígitos) -> dígito 7 -> `2000000055077` (13 dígitos).
pub fn generate_internal_ean13(internal_code: &str) -> Result<String, Ean13Error> {
    let clean: String = internal_code
        .trim()
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect();
    if clean.is_empty() {
        return Err(Ean13Error::NonNumeric(internal_code.to_string()));
    }
    if clean.len() > 11 {
        return Err(Ean13Error::CodeTooLong(internal_code.to_string()));
    }

    let digits12 = format!("2{:0>11}", clean);
    let check = calculate_check_digit(&digits12)?;
    Ok(format!("{}{}", digits12, check))
}
