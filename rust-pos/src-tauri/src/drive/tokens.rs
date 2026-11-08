//! Guarda el token de actualización y el código de recuperación fuera de la base (R73).
//!
//! En escritorio vive en el llavero del sistema (Credential Manager en Windows,
//! Keychain en macOS). Nunca se escribe en SQLite ni en el log de eventos.

use std::sync::Mutex;

pub trait SecretStore: Send + Sync {
    fn get(&self, name: &str) -> Result<Option<String>, String>;
    fn set(&self, name: &str, value: &str) -> Result<(), String>;
    fn clear(&self, name: &str) -> Result<(), String>;
}

pub const REFRESH_TOKEN: &str = "drive-refresh-token";
pub const RECOVERY_CODE: &str = "drive-recovery-code";
const SERVICE: &str = "mx.zyra.zyra";

pub struct KeyringStore;

impl SecretStore for KeyringStore {
    fn get(&self, name: &str) -> Result<Option<String>, String> {
        let entry = keyring::Entry::new(SERVICE, name).map_err(|e| e.to_string())?;
        match entry.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        let entry = keyring::Entry::new(SERVICE, name).map_err(|e| e.to_string())?;
        entry.set_password(value).map_err(|e| e.to_string())
    }

    fn clear(&self, name: &str) -> Result<(), String> {
        let entry = keyring::Entry::new(SERVICE, name).map_err(|e| e.to_string())?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// Para pruebas: no toca el llavero real.
#[derive(Default)]
pub struct MemoryStore(Mutex<Vec<(String, String)>>);

impl SecretStore for MemoryStore {
    fn get(&self, name: &str) -> Result<Option<String>, String> {
        let items = self.0.lock().map_err(|e| e.to_string())?;
        Ok(items
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone()))
    }

    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        let mut items = self.0.lock().map_err(|e| e.to_string())?;
        items.retain(|(k, _)| k != name);
        items.push((name.to_string(), value.to_string()));
        Ok(())
    }

    fn clear(&self, name: &str) -> Result<(), String> {
        let mut items = self.0.lock().map_err(|e| e.to_string())?;
        items.retain(|(k, _)| k != name);
        Ok(())
    }
}
