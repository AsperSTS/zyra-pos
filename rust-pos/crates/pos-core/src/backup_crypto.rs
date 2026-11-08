//! Cifrado de respaldos para la nube (R73, T7.5).
//!
//! ChaCha20-Poly1305 con clave derivada (PBKDF2-HMAC-SHA256) de un código de
//! recuperación que se muestra una sola vez. Sin ese código el respaldo no se abre.
//!
//! Formato: `ZYRAB1` (6) ‖ sal (16) ‖ nonce (12) ‖ texto cifrado con etiqueta.

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use rand::RngCore;

use crate::auth::pbkdf2_hmac_sha256;
use crate::error::{Error, Result};

const MAGIC: &[u8; 6] = b"ZYRAB1";
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const HEADER_LEN: usize = MAGIC.len() + SALT_LEN + NONCE_LEN;
const KDF_ITERATIONS: u32 = 100_000;
/// Sin 0, O, 1, I, L: el código se imprime y se teclea a mano.
const ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ_";
const CODE_BYTES: usize = 20;

/// Código de 160 bits en 8 grupos de 4 caracteres, por ejemplo `AB3D-…`.
pub fn generate_recovery_code() -> String {
    let mut bytes = [0u8; CODE_BYTES];
    rand::rng().fill_bytes(&mut bytes);
    encode_code(&bytes)
}

fn encode_code(bytes: &[u8; CODE_BYTES]) -> String {
    let mut chars = Vec::with_capacity(32);
    let mut acc: u32 = 0;
    let mut bits = 0;
    for b in bytes {
        acc = (acc << 8) | u32::from(*b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            if let Some(c) = ALPHABET.get(((acc >> bits) & 31) as usize) {
                chars.push(*c as char);
            }
        }
    }
    chars
        .chunks(4)
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("-")
}

/// Quita guiones y espacios y pasa a mayúsculas, para tolerar cómo se teclea.
fn normalize_code(code: &str) -> String {
    code.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn derive_key(code: &str, salt: &[u8]) -> [u8; 32] {
    pbkdf2_hmac_sha256(normalize_code(code).as_bytes(), salt, KDF_ITERATIONS)
}

fn check_code_shape(code: &str) -> Result<()> {
    if normalize_code(code).len() != 32 {
        return Err(Error::msg(
            "El código de recuperación debe tener 32 caracteres.",
        ));
    }
    Ok(())
}

/// Cifra un respaldo. Cada llamada usa sal y nonce nuevos.
pub fn encrypt_backup(plain: &[u8], code: &str) -> Result<Vec<u8>> {
    check_code_shape(code)?;
    let mut salt = [0u8; SALT_LEN];
    let mut nonce = [0u8; NONCE_LEN];
    rand::rng().fill_bytes(&mut salt);
    rand::rng().fill_bytes(&mut nonce);

    let key = derive_key(code, &salt);
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&key));
    let sealed = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: plain,
                aad: MAGIC,
            },
        )
        .map_err(|_| Error::msg("No se pudo cifrar el respaldo."))?;

    let mut out = Vec::with_capacity(HEADER_LEN + sealed.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&sealed);
    Ok(out)
}

/// Abre un respaldo cifrado. Falla igual con código incorrecto o archivo alterado.
pub fn decrypt_backup(blob: &[u8], code: &str) -> Result<Vec<u8>> {
    check_code_shape(code)?;
    let not_backup = || Error::msg("El archivo no es un respaldo cifrado de Zyra.");
    let (magic, rest) = blob.split_at_checked(MAGIC.len()).ok_or_else(not_backup)?;
    let (salt, rest) = rest.split_at_checked(SALT_LEN).ok_or_else(not_backup)?;
    let (nonce, body) = rest.split_at_checked(NONCE_LEN).ok_or_else(not_backup)?;
    if magic != MAGIC || body.is_empty() {
        return Err(not_backup());
    }
    let key = derive_key(code, salt);
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&key));
    cipher
        .decrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: body,
                aad: MAGIC,
            },
        )
        .map_err(|_| Error::msg("Código de recuperación incorrecto o respaldo alterado."))
}
