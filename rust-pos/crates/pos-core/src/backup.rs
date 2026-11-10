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

/// Respaldos `pos-<ms>.db` de la carpeta, del más viejo al más nuevo.
fn list_backups(backup_dir: &Path) -> Result<Vec<(i64, PathBuf)>> {
    let mut backups: Vec<(i64, PathBuf)> = Vec::new();
    for entry in fs::read_dir(backup_dir)?.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("db") {
            continue;
        }
        let stamp = path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|stem| stem.strip_prefix("pos-"))
            .and_then(|ts| ts.parse::<i64>().ok());
        if let Some(ts) = stamp {
            backups.push((ts, path));
        }
    }
    backups.sort_by_key(|(ts, _)| *ts);
    Ok(backups)
}

/// Cuáles respaldos se conservan (R73), con `backups` ordenados del más viejo al más nuevo:
/// los 12 más recientes de hoy, el último de cada día de los últimos 14 y el último de cada
/// semana de las 8 anteriores.
fn backups_to_keep(backups: &[(i64, PathBuf)], now: i64) -> std::collections::HashSet<PathBuf> {
    let ms_day = 86_400_000i64;
    let ms_week = 7 * ms_day;
    let today_start = now - (now % ms_day);
    let fourteen_days_ago = now - 14 * ms_day;
    let eight_weeks_ago = now - 8 * ms_week;

    let mut keep = std::collections::HashSet::new();
    for (ts, path) in backups.iter().rev() {
        if *ts >= today_start && keep.len() < 12 {
            keep.insert(path.clone());
        }
    }
    let mut day_slots = std::collections::HashMap::new();
    let mut week_slots = std::collections::HashMap::new();
    for (ts, path) in backups {
        if *ts >= fourteen_days_ago && *ts < today_start {
            day_slots.insert(*ts / ms_day, path.clone());
        }
        if *ts >= eight_weeks_ago && *ts < fourteen_days_ago {
            week_slots.insert(*ts / ms_week, path.clone());
        }
    }
    keep.extend(day_slots.into_values());
    keep.extend(week_slots.into_values());
    keep
}

/// Aplica la retención de respaldos (R73):
/// Últimos 12 del día actual, 1 por día los últimos 14 días y 1 por semana las últimas 8 semanas.
pub fn apply_retention_policy(backup_dir: &Path, now: i64) -> Result<()> {
    let backups = list_backups(backup_dir)?;
    let keep = backups_to_keep(&backups, now);
    for (ts, path) in backups {
        if !keep.contains(&path) {
            let _ = fs::remove_file(&path);
            let manifest = backup_dir.join(format!("pos-{ts}.manifest.json"));
            let _ = fs::remove_file(manifest);
        }
    }
    Ok(())
}

/// Comprueba el respaldo antes de restaurarlo: huella del manifiesto (si hay) y `quick_check` (R74).
fn verify_backup_file(backup_path: &Path) -> Result<()> {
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
    let probe =
        Connection::open_with_flags(backup_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let check: String = probe.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    if check != "ok" {
        return Err(Error::msg(format!("Respaldo dañado: {check}")));
    }
    Ok(())
}

/// Identidad nueva para la copia restaurada (B10): evita colisiones con el equipo original y
/// borra los emparejamientos viejos para obligar a emparejar de nuevo.
fn reset_identity(conn: &Connection, device_name: &str) -> Result<()> {
    let new_device_id = Uuid::now_v7().to_string();
    let clean: String = new_device_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let new_short = clean
        .get(clean.len().saturating_sub(4)..)
        .unwrap_or(&clean)
        .to_uppercase();
    let new_token: String = Uuid::now_v7()
        .simple()
        .to_string()
        .chars()
        .take(16)
        .collect();

    meta_set(conn, "device_id", &new_device_id)?;
    meta_set(conn, "short_code", &new_short)?;
    meta_set(conn, "sync_token", &new_token)?;
    meta_set(conn, "device_name", device_name)?;
    meta_set(conn, "last_seq", "0")?;
    meta_set(conn, "last_hlc", "")?;
    conn.execute("DELETE FROM peers", [])?;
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

    verify_backup_file(backup_path)?;

    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(backup_path, target_path)?;

    // Abrir y regenerar identidad para evitar colisiones (B10)
    let conn = Connection::open(target_path)?;
    crate::db::configure(&conn)?;

    reset_identity(&conn, new_device_name)?;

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
