//! Emparejamiento y protección del tráfico entre equipos.
//!
//! Modelo:
//! - El equipo que muestra el QR genera un token de un solo uso (256 bits)
//!   que vence en 5 minutos. El token viaja solo dentro del QR, nunca por red.
//! - Ambos equipos prueban que conocen el token con un HMAC; de ahí se deriva
//!   una clave de sesión por par de equipos con HKDF.
//! - Cada petición viaja cifrada y autenticada (ChaCha20-Poly1305). Los
//!   datos asociados (AAD) atan el mensaje a su ruta, equipo, hora y nonce,
//!   así que no se puede cambiar la ruta ni reenviar la petición con otra hora.
//! - Peticiones con reloj fuera de ±2 min o nonce repetido se rechazan.

use std::collections::HashMap;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    ChaCha20Poly1305, Key, Nonce,
};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::Sha256;
use subtle::ConstantTimeEq;

pub const PAIR_TTL_MS: i64 = 5 * 60 * 1000;
pub const CLOCK_SKEW_MS: i64 = 2 * 60 * 1000;
const NONCE_TTL_MS: i64 = 10 * 60 * 1000;
pub const MAX_PAIR_ATTEMPTS: u32 = 5;

type HmacSha256 = Hmac<Sha256>;

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    rand::rng().fill_bytes(&mut out);
    out
}

/// Token de emparejamiento de un solo uso.
pub struct PendingPairing {
    pub token: [u8; 32],
    pub expires_at: i64,
    pub failures: u32,
}

impl PendingPairing {
    pub fn new(now: i64) -> Self {
        Self {
            token: random_bytes(),
            expires_at: now + PAIR_TTL_MS,
            failures: 0,
        }
    }

    pub fn is_active(&self, now: i64) -> bool {
        now < self.expires_at && self.failures < MAX_PAIR_ATTEMPTS
    }
}

/// HMAC acepta claves de cualquier tamaño, así que `None` no ocurre en la práctica.
/// Si ocurriera, la prueba queda vacía y `verify_hex_proof` la rechaza (falla cerrado).
fn hmac(key: &[u8], message: &str) -> Option<Vec<u8>> {
    let mut mac = <HmacSha256 as Mac>::new_from_slice(key).ok()?;
    mac.update(message.as_bytes());
    Some(mac.finalize().into_bytes().to_vec())
}

/// Prueba que el equipo que pide emparejar conoce el token del QR.
pub fn pair_request_proof(token: &[u8], requester: &str, host: &str) -> String {
    hmac(token, &format!("pair-request|{requester}|{host}"))
        .map(hex::encode)
        .unwrap_or_default()
}

/// Prueba que el equipo que muestra el QR también conoce el token.
pub fn pair_ack_proof(token: &[u8], requester: &str, host: &str) -> String {
    hmac(token, &format!("pair-ack|{requester}|{host}"))
        .map(hex::encode)
        .unwrap_or_default()
}

pub fn verify_hex_proof(expected_hex: &str, provided_hex: &str) -> bool {
    match (hex::decode(expected_hex), hex::decode(provided_hex)) {
        (Ok(a), Ok(b)) => !a.is_empty() && a.len() == b.len() && bool::from(a.ct_eq(&b)),
        _ => false,
    }
}

/// Clave de sesión por par de equipos. Los ids se ordenan para que ambos lados
/// deriven exactamente la misma clave.
pub fn derive_session_key(token: &[u8], a: &str, b: &str) -> Result<[u8; 32], String> {
    let (first, second) = if a <= b { (a, b) } else { (b, a) };
    let hk = Hkdf::<Sha256>::new(Some(b"zyra-pair-salt-v1"), token);
    let mut key = [0u8; 32];
    hk.expand(
        format!("zyra-session-v1|{first}|{second}").as_bytes(),
        &mut key,
    )
    .map_err(|_| "No se pudo derivar la clave de sesión.".to_string())?;
    Ok(key)
}

pub fn encode_key(key: &[u8; 32]) -> String {
    hex::encode(key)
}

pub fn decode_key(value: &str) -> Option<[u8; 32]> {
    let bytes = hex::decode(value).ok()?;
    bytes.try_into().ok()
}

/// Datos asociados que se autentican junto con el cuerpo cifrado.
pub fn request_aad(path: &str, device: &str, ts: i64, nonce_b64: &str) -> Vec<u8> {
    format!("req|{path}|{device}|{ts}|{nonce_b64}").into_bytes()
}

pub fn response_aad(path: &str, request_nonce_b64: &str, ts: i64, nonce_b64: &str) -> Vec<u8> {
    format!("resp|{path}|{request_nonce_b64}|{ts}|{nonce_b64}").into_bytes()
}

pub struct Sealed {
    pub nonce_b64: String,
    pub ciphertext: Vec<u8>,
}

pub fn seal(
    key: &[u8; 32],
    aad: impl Fn(&str) -> Vec<u8>,
    plaintext: &[u8],
) -> Result<Sealed, String> {
    let nonce_bytes: [u8; 12] = random_bytes();
    let nonce_b64 = URL_SAFE_NO_PAD.encode(nonce_bytes);
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    let aad_bytes = aad(&nonce_b64);
    let ciphertext = cipher
        .encrypt(
            Nonce::from_slice(&nonce_bytes),
            Payload {
                msg: plaintext,
                aad: &aad_bytes,
            },
        )
        .map_err(|_| "No se pudo cifrar el mensaje.".to_string())?;
    Ok(Sealed {
        nonce_b64,
        ciphertext,
    })
}

pub fn open(
    key: &[u8; 32],
    nonce_b64: &str,
    aad: &[u8],
    ciphertext: &[u8],
) -> Result<Vec<u8>, String> {
    let nonce_bytes = URL_SAFE_NO_PAD
        .decode(nonce_b64)
        .map_err(|_| "nonce inválido".to_string())?;
    if nonce_bytes.len() != 12 {
        return Err("nonce inválido".to_string());
    }
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    cipher
        .decrypt(
            Nonce::from_slice(&nonce_bytes),
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map_err(|_| "mensaje alterado o clave incorrecta".to_string())
}

/// Recuerda los nonces recientes para rechazar peticiones repetidas.
#[derive(Default)]
pub struct ReplayGuard {
    seen: HashMap<String, i64>,
}

impl ReplayGuard {
    /// Valida la hora y el nonce de una petición. Registra el nonce si es nuevo.
    pub fn check(
        &mut self,
        device: &str,
        nonce_b64: &str,
        ts: i64,
        now: i64,
    ) -> Result<(), String> {
        if (now - ts).abs() > CLOCK_SKEW_MS {
            return Err("reloj fuera de rango".to_string());
        }
        self.seen.retain(|_, seen_at| now - *seen_at < NONCE_TTL_MS);
        let key = format!("{device}|{nonce_b64}");
        if self.seen.contains_key(&key) {
            return Err("petición repetida".to_string());
        }
        self.seen.insert(key, now);
        Ok(())
    }
}

/// Codifica el código que muestra el QR. Va en base64url para que el escáner
/// lo entregue sin cambios.
pub fn encode_pair_payload(json: &str) -> String {
    format!("ZYRA1:{}", URL_SAFE_NO_PAD.encode(json.as_bytes()))
}

pub fn decode_pair_payload(text: &str) -> Result<String, String> {
    let body = text
        .trim()
        .strip_prefix("ZYRA1:")
        .ok_or("Ese código no es de Zyra.")?;
    let bytes = URL_SAFE_NO_PAD
        .decode(body)
        .map_err(|_| "El código está dañado.".to_string())?;
    String::from_utf8(bytes).map_err(|_| "El código está dañado.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_key_is_the_same_on_both_sides() {
        let token = random_bytes::<32>();
        let a = derive_session_key(&token, "mac-id", "phone-id").unwrap();
        let b = derive_session_key(&token, "phone-id", "mac-id").unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn session_key_changes_with_token() {
        let a = derive_session_key(&random_bytes::<32>(), "mac", "phone").unwrap();
        let b = derive_session_key(&random_bytes::<32>(), "mac", "phone").unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn seal_and_open_round_trip() {
        let key = random_bytes::<32>();
        let sealed = seal(&key, |n| request_aad("/v2/state", "dev", 1000, n), b"hola").unwrap();
        let plain = open(
            &key,
            &sealed.nonce_b64,
            &request_aad("/v2/state", "dev", 1000, &sealed.nonce_b64),
            &sealed.ciphertext,
        )
        .unwrap();
        assert_eq!(plain, b"hola");
    }

    #[test]
    fn tampered_ciphertext_is_rejected() {
        let key = random_bytes::<32>();
        let mut sealed = seal(
            &key,
            |n| request_aad("/v2/state", "dev", 1000, n),
            b"venta 100",
        )
        .unwrap();
        sealed.ciphertext[0] ^= 0x01;
        let result = open(
            &key,
            &sealed.nonce_b64,
            &request_aad("/v2/state", "dev", 1000, &sealed.nonce_b64),
            &sealed.ciphertext,
        );
        assert!(result.is_err());
    }

    #[test]
    fn changing_the_path_breaks_authentication() {
        let key = random_bytes::<32>();
        let sealed = seal(&key, |n| request_aad("/v2/state", "dev", 1000, n), b"x").unwrap();
        let result = open(
            &key,
            &sealed.nonce_b64,
            &request_aad("/v2/events/push", "dev", 1000, &sealed.nonce_b64),
            &sealed.ciphertext,
        );
        assert!(result.is_err());
    }

    #[test]
    fn wrong_key_is_rejected() {
        let sealed = seal(
            &random_bytes::<32>(),
            |n| request_aad("/p", "d", 1, n),
            b"x",
        )
        .unwrap();
        let result = open(
            &random_bytes::<32>(),
            &sealed.nonce_b64,
            &request_aad("/p", "d", 1, &sealed.nonce_b64),
            &sealed.ciphertext,
        );
        assert!(result.is_err());
    }

    #[test]
    fn replayed_nonce_is_rejected_and_stale_clock_too() {
        let mut guard = ReplayGuard::default();
        let now = 10_000_000;
        assert!(guard.check("dev", "nonce-1", now, now).is_ok());
        assert!(guard.check("dev", "nonce-1", now, now).is_err());
        assert!(guard
            .check("dev", "nonce-2", now - CLOCK_SKEW_MS - 1, now)
            .is_err());
        assert!(guard
            .check("dev", "nonce-3", now + CLOCK_SKEW_MS + 1, now)
            .is_err());
    }

    #[test]
    fn pair_proofs_need_the_same_token() {
        let token = random_bytes::<32>();
        let proof = pair_request_proof(&token, "phone", "mac");
        assert!(verify_hex_proof(
            &proof,
            &pair_request_proof(&token, "phone", "mac")
        ));
        let other = random_bytes::<32>();
        assert!(!verify_hex_proof(
            &proof,
            &pair_request_proof(&other, "phone", "mac")
        ));
        assert!(!verify_hex_proof(
            &proof,
            &pair_request_proof(&token, "intruder", "mac")
        ));
    }

    #[test]
    fn pairing_expires_and_locks_after_failures() {
        let mut pending = PendingPairing::new(0);
        assert!(pending.is_active(1));
        assert!(!pending.is_active(PAIR_TTL_MS));
        pending.failures = MAX_PAIR_ATTEMPTS;
        assert!(!pending.is_active(1));
    }

    #[test]
    fn pair_payload_round_trip() {
        let json = r#"{"v":2,"name":"Caja Mac"}"#;
        let encoded = encode_pair_payload(json);
        assert_eq!(decode_pair_payload(&encoded).unwrap(), json);
        assert!(decode_pair_payload("https://example.com").is_err());
    }
}
