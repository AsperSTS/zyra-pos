//! Respaldo, restauración e identidad (B10, R73, R74).
//!
//! Garantiza copias seguras de la base de datos con VACUUM INTO, archivos temporales
//! para protección contra apagones, verificación de integridad con PRAGMA quick_check
//! y generación de nueva identidad (device_id y short_code) al restaurar para evitar
//! colisiones con eventos existentes.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::auth::{self, Actor, Permission};
use crate::clock::Clock;
use crate::error::{Error, Result};
use crate::store::{meta_set, Store};
use crate::Event;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupManifest {
    pub sha256: String,
    pub created_at: i64,
    pub schema_version: u32,
    pub event_count: i64,
    pub device_id: String,
    pub store_id: String,
}

/// Genera un respaldo atómico con VACUUM INTO, manifiesto JSON y política de retención (R73).
pub fn create_backup(actor: &Actor, store: &Store, backup_dir: &Path) -> Result<PathBuf> {
    auth::require(actor, Permission::Respaldar, store.clock.now_ms())?;
    fs::create_dir_all(backup_dir)?;

    let now = store.clock.now_ms();
    let base_name = format!("pos-{now}.db");
    let tmp_path = backup_dir.join(format!("{base_name}.tmp"));
    let target_path = backup_dir.join(&base_name);
    let manifest_path = backup_dir.join(format!("pos-{now}.manifest.json"));

    // VACUUM INTO a un archivo temporal para que un apagón no deje un archivo dañado
    let tmp_str = tmp_path
        .to_str()
        .ok_or_else(|| Error::msg("ruta temporal no válida"))?;
    store.conn.execute("VACUUM INTO ?1", params![tmp_str])?;

    let file_bytes = fs::read(&tmp_path)?;
    let sha256 = format!("{:x}", Sha256::digest(&file_bytes));

    let schema_version: u32 = store
        .conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let event_count: i64 = store
        .conn
        .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))?;

    let manifest = BackupManifest {
        sha256,
        created_at: now,
        schema_version,
        event_count,
        device_id: store.device_id.clone(),
        store_id: store.store_id.clone(),
    };

    fs::write(&manifest_path, serde_json::to_string_pretty(&manifest)?)?;
    fs::rename(&tmp_path, &target_path)?;

    apply_retention_policy(backup_dir, now)?;
    Ok(target_path)
}

/// Aplica la retención de respaldos (R73):
/// Últimos 12 del día actual, 1 por día los últimos 14 días y 1 por semana las últimas 8 semanas.
pub fn apply_retention_policy(backup_dir: &Path, now: i64) -> Result<()> {
    let entries = fs::read_dir(backup_dir)?;
    let mut backups: Vec<(i64, PathBuf)> = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("db") {
            if let Some(file_stem) = path.file_stem().and_then(|s| s.to_str()) {
                if let Some(ts_str) = file_stem.strip_prefix("pos-") {
                    if let Ok(ts) = ts_str.parse::<i64>() {
                        backups.push((ts, path));
                    }
                }
            }
        }
    }

    backups.sort_by_key(|(ts, _)| *ts);
    let ms_day = 86_400_000i64;
    let ms_week = 7 * ms_day;

    let today_start = now - (now % ms_day);
    let fourteen_days_ago = now - 14 * ms_day;
    let eight_weeks_ago = now - 8 * ms_week;

    let mut to_keep = std::collections::HashSet::new();

    // 1. Hasta 12 del día actual (los más recientes)
    let today_backups: Vec<_> = backups
        .iter()
        .filter(|(ts, _)| *ts >= today_start)
        .collect();
    for (_, path) in today_backups.iter().rev().take(12) {
        to_keep.insert((*path).clone());
    }

    // 2. Uno por día los últimos 14 días
    let mut day_slots = std::collections::HashMap::new();
    for (ts, path) in &backups {
        if *ts >= fourteen_days_ago && *ts < today_start {
            let day_key = *ts / ms_day;
            day_slots.insert(day_key, path.clone());
        }
    }
    for path in day_slots.values() {
        to_keep.insert(path.clone());
    }

    // 3. Uno por semana las últimas 8 semanas
    let mut week_slots = std::collections::HashMap::new();
    for (ts, path) in &backups {
        if *ts >= eight_weeks_ago && *ts < fourteen_days_ago {
            let week_key = *ts / ms_week;
            week_slots.insert(week_key, path.clone());
        }
    }
    for path in week_slots.values() {
        to_keep.insert(path.clone());
    }

    // Eliminar los respaldos y manifiestos que no se conservan
    for (ts, path) in backups {
        if !to_keep.contains(&path) {
            let _ = fs::remove_file(&path);
            let manifest = backup_dir.join(format!("pos-{ts}.manifest.json"));
            let _ = fs::remove_file(manifest);
        }
    }

    Ok(())
}

/// Restaura un respaldo generando un nuevo device_id y short_code (B10, R74).
/// Solo permitido para el rol Dueño.
pub fn restore_backup(
    actor: &Actor,
    backup_path: &Path,
    target_path: &Path,
    new_device_name: &str,
    clock: Arc<dyn Clock>,
) -> Result<Store> {
    auth::require(actor, Permission::RestaurarRespaldo, clock.now_ms())?;

    // Verificar manifiesto si existe
    if let Some(file_name) = backup_path.file_name().and_then(|f| f.to_str()) {
        let manifest_name = file_name.replace(".db", ".manifest.json");
        let manifest_path = backup_path.with_file_name(manifest_name);
        if manifest_path.exists() {
            let manifest_str = fs::read_to_string(&manifest_path)?;
            let manifest: BackupManifest = serde_json::from_str(&manifest_str)?;
            let file_bytes = fs::read(backup_path)?;
            let current_sha256 = format!("{:x}", Sha256::digest(&file_bytes));
            if current_sha256 != manifest.sha256 {
                return Err(Error::msg(
                    "El archivo de respaldo fue alterado o está incompleto",
                ));
            }
        }
    }

    // PRAGMA quick_check sobre el archivo antes de restaurar (R74)
    {
        let probe =
            Connection::open_with_flags(backup_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let check: String = probe.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
        if check != "ok" {
            return Err(Error::msg(format!("Respaldo dañado: {check}")));
        }
    }

    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(backup_path, target_path)?;

    // Abrir y regenerar identidad para evitar colisiones (B10)
    let conn = Connection::open(target_path)?;
    crate::db::configure(&conn)?;

    let new_device_id = Uuid::now_v7().to_string();
    let clean: String = new_device_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let new_short = clean[clean.len() - 4..].to_uppercase();
    let new_token = Uuid::now_v7().simple().to_string()[..16].to_string();

    meta_set(&conn, "device_id", &new_device_id)?;
    meta_set(&conn, "short_code", &new_short)?;
    meta_set(&conn, "sync_token", &new_token)?;
    meta_set(&conn, "device_name", new_device_name)?;
    meta_set(&conn, "last_seq", "0")?;
    meta_set(&conn, "last_hlc", "")?;

    // Limpiar emparejamientos viejos para forzar emparejamiento con la nueva identidad
    conn.execute("DELETE FROM peers", [])?;

    let mut store = Store::finish_conn(conn, new_device_name, clock)?;
    store.rebuild()?;
    Ok(store)
}

/// Recupera una base vacía desde cero a partir de eventos completos de otro equipo.
pub fn recover_from_peer(
    actor: &Actor,
    store_id: &str,
    device_name: &str,
    target_path: &Path,
    peer_events: &[Event],
    clock: Arc<dyn Clock>,
) -> Result<Store> {
    auth::require(actor, Permission::RestaurarRespaldo, clock.now_ms())?;
    if target_path.exists() {
        fs::remove_file(target_path)?;
    }

    let mut store = Store::open_with_clock(target_path, device_name, clock)?;
    meta_set(&store.conn, "store_id", store_id)?;
    store.store_id = store_id.to_string();

    store.import_applied(peer_events)?;
    store.rebuild()?;
    Ok(store)
}
