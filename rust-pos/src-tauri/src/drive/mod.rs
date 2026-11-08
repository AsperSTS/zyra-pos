//! Respaldo cifrado en Google Drive (R73, T7.5).
//!
//! El respaldo se cifra en el equipo con el código de recuperación antes de subir.
//! Drive solo guarda bytes opacos; con el permiso `drive.file` la app únicamente ve
//! los archivos que ella misma creó.

pub mod api;
pub mod oauth;
pub mod service;
pub mod tokens;

use std::fs;
use std::path::Path;
use std::sync::Arc;

use pos_core::auth::Actor;
use pos_core::backup::{create_backup, restore_backup};
use pos_core::backup_crypto::{decrypt_backup, encrypt_backup};
use pos_core::{Clock, Store};

/// Copias que se conservan en Drive (R73).
pub const KEEP_COPIES: usize = 8;
const NAME_PREFIX: &str = "zyra-";
const NAME_SUFFIX: &str = ".zbak";
const DAY_MS: i64 = 86_400_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteFile {
    pub id: String,
    pub name: String,
}

impl RemoteFile {
    /// Momento de la copia, tomado del nombre `zyra-<ms>.zbak`.
    pub fn created_ms(&self) -> Option<i64> {
        self.name
            .strip_prefix(NAME_PREFIX)?
            .strip_suffix(NAME_SUFFIX)?
            .parse()
            .ok()
    }
}

/// Almacén remoto de respaldos. `api::DriveClient` es la implementación real.
pub trait RemoteStore {
    fn upload(&self, name: &str, data: &[u8]) -> Result<RemoteFile, String>;
    fn list(&self) -> Result<Vec<RemoteFile>, String>;
    fn download(&self, id: &str) -> Result<Vec<u8>, String>;
    fn delete(&self, id: &str) -> Result<(), String>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frequency {
    Daily,
    Weekly,
    Monthly,
}

impl Frequency {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "daily" => Some(Self::Daily),
            "weekly" => Some(Self::Weekly),
            "monthly" => Some(Self::Monthly),
            _ => None,
        }
    }

    fn interval_ms(self) -> i64 {
        match self {
            Self::Daily => DAY_MS,
            Self::Weekly => 7 * DAY_MS,
            Self::Monthly => 30 * DAY_MS,
        }
    }
}

/// ¿Toca respaldar? Sin copia previa siempre toca.
pub fn is_due(freq: Frequency, last_ms: Option<i64>, now_ms: i64) -> bool {
    match last_ms {
        None => true,
        Some(last) => now_ms.saturating_sub(last) >= freq.interval_ms(),
    }
}

/// Ids de las copias más viejas que exceden `keep`. Ignora archivos ajenos.
pub fn files_to_prune(files: &[RemoteFile], keep: usize) -> Vec<String> {
    let mut mine: Vec<(i64, &RemoteFile)> = files
        .iter()
        .filter_map(|f| f.created_ms().map(|ms| (ms, f)))
        .collect();
    mine.sort_by_key(|(ms, _)| std::cmp::Reverse(*ms));
    mine.into_iter()
        .skip(keep)
        .map(|(_, f)| f.id.clone())
        .collect()
}

/// Copia local en claro lista para cifrar. Se toma con la base tomada y se sube sin ella.
pub struct Snapshot {
    path: std::path::PathBuf,
    created_ms: i64,
}

pub fn take_snapshot(actor: &Actor, store: &Store, work_dir: &Path) -> Result<Snapshot, String> {
    let path = create_backup(actor, store, work_dir).map_err(|e| e.to_string())?;
    Ok(Snapshot {
        path,
        created_ms: store.clock.now_ms(),
    })
}

/// Cifra, sube y poda. El archivo en claro se borra siempre.
pub fn upload_snapshot(
    snap: Snapshot,
    remote: &dyn RemoteStore,
    code: &str,
) -> Result<RemoteFile, String> {
    let result = upload_encrypted(&snap, remote, code);
    wipe_plain_backup(&snap.path);
    let file = result?;
    for id in files_to_prune(&remote.list()?, KEEP_COPIES) {
        remote.delete(&id)?;
    }
    Ok(file)
}

pub fn backup_to_drive(
    actor: &Actor,
    store: &Store,
    remote: &dyn RemoteStore,
    code: &str,
    work_dir: &Path,
) -> Result<RemoteFile, String> {
    upload_snapshot(take_snapshot(actor, store, work_dir)?, remote, code)
}

fn upload_encrypted(
    snap: &Snapshot,
    remote: &dyn RemoteStore,
    code: &str,
) -> Result<RemoteFile, String> {
    let plain = fs::read(&snap.path).map_err(|e| e.to_string())?;
    let blob = encrypt_backup(&plain, code).map_err(|e| e.to_string())?;
    let name = format!("{NAME_PREFIX}{}{NAME_SUFFIX}", snap.created_ms);
    remote.upload(&name, &blob)
}

fn wipe_plain_backup(plain_path: &Path) {
    let manifest = plain_path.with_extension("manifest.json");
    let _ = fs::remove_file(plain_path);
    let _ = fs::remove_file(manifest);
}

/// Descarga, descifra y restaura con identidad nueva del equipo (R74).
pub fn restore_from_drive(
    actor: &Actor,
    remote: &dyn RemoteStore,
    file_id: &str,
    code: &str,
    work_dir: &Path,
    target_db: &Path,
    clock: Arc<dyn Clock>,
) -> Result<Store, String> {
    let blob = remote.download(file_id)?;
    let plain = decrypt_backup(&blob, code).map_err(|e| e.to_string())?;
    fs::create_dir_all(work_dir).map_err(|e| e.to_string())?;
    let tmp = work_dir.join("restaurar-desde-drive.db");
    fs::write(&tmp, plain).map_err(|e| e.to_string())?;
    let restored = restore_backup(actor, &tmp, target_db, "Equipo restaurado", clock);
    let _ = fs::remove_file(&tmp);
    restored.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
