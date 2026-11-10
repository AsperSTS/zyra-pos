//! Criptografía del PIN: PBKDF2-HMAC-SHA256 con sal, validación de PINs débiles y comparación en tiempo constante.

use sha2::{Digest, Sha256};

use super::*;

// ── Criptografía del PIN (PBKDF2-HMAC-SHA256, 100 000 iteraciones) ────────

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k_pad = [0u8; 64];
    if key.len() > 64 {
        let digest = Sha256::digest(key);
        k_pad[..32].copy_from_slice(&digest);
    } else {
        k_pad[..key.len()].copy_from_slice(key);
    }

    let mut inner_pad = [0u8; 64];
    let mut outer_pad = [0u8; 64];
    for i in 0..64 {
        inner_pad[i] = k_pad[i] ^ 0x36;
        outer_pad[i] = k_pad[i] ^ 0x5c;
    }

    let mut inner = Sha256::new();
    inner.update(inner_pad);
    inner.update(data);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(outer_pad);
    outer.update(inner_hash);
    outer.finalize().into()
}

pub fn pbkdf2_hmac_sha256(secret: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut initial = Vec::with_capacity(salt.len() + 4);
    initial.extend_from_slice(salt);
    initial.extend_from_slice(&1u32.to_be_bytes());

    let mut u = hmac_sha256(secret, &initial);
    let mut result = u;

    for _ in 1..iterations {
        u = hmac_sha256(secret, &u);
        for i in 0..32 {
            result[i] ^= u[i];
        }
    }

    result
}

pub fn validate_pin(pin: &str) -> Result<()> {
    if pin.len() != 4 || !pin.chars().all(|c| c.is_ascii_digit()) {
        return Err(CoreError::Auth("El PIN debe tener 4 dígitos.".into()));
    }
    if WEAK_PINS.contains(&pin) {
        return Err(CoreError::WeakPin(
            "Ese PIN es demasiado obvio. Elija uno que no sea fácil de adivinar.".into(),
        ));
    }
    Ok(())
}

pub fn hash_pin(pin: &str, salt: Option<&str>) -> (String, String) {
    let salt_str = match salt {
        Some(s) => s.to_string(),
        None => {
            let mut buf = [0u8; 16];
            rand::fill(&mut buf);
            hex::encode(buf)
        }
    };

    let digest = pbkdf2_hmac_sha256(pin.as_bytes(), salt_str.as_bytes(), PIN_ITERATIONS);
    (hex::encode(digest), salt_str)
}

pub fn format_pin_hash(digest: &str, salt: &str) -> String {
    format!("{digest}:{salt}")
}

pub fn verify_pin(pin: &str, stored_hash: &str) -> bool {
    let (expected_digest, salt) = if let Some((d, s)) = stored_hash.split_once(':') {
        (d, s)
    } else if let Some((d, s)) = stored_hash.split_once('$') {
        (d, s)
    } else {
        return false;
    };

    let (candidate, _) = hash_pin(pin, Some(salt));
    constant_time_eq(candidate.as_bytes(), expected_digest.as_bytes())
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}
