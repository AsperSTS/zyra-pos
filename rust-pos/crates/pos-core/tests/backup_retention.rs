//! Retención de respaldos (R73): 12 de hoy, 1 por día 14 días, 1 por semana 8 semanas.

use std::fs;
use std::path::Path;

use pos_core::backup::apply_retention_policy;

const DIA: i64 = 86_400_000;
// 2026-06-17 15:00 UTC aprox.: no es múltiplo de día, así hay horas "de hoy" antes y después.
const AHORA: i64 = 20_621 * DIA + 15 * 3_600_000;

fn crear(dir: &Path, ts: i64) {
    fs::write(dir.join(format!("pos-{ts}.db")), b"x").unwrap();
    fs::write(dir.join(format!("pos-{ts}.manifest.json")), b"{}").unwrap();
}

fn quedan(dir: &Path) -> Vec<i64> {
    let mut v: Vec<i64> = fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.strip_prefix("pos-")?.strip_suffix(".db")?.parse().ok()
        })
        .collect();
    v.sort();
    v
}

fn carpeta(nombre: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("pos-retencion-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn de_hoy_se_conservan_solo_los_12_mas_recientes() {
    let dir = carpeta("hoy");
    let inicio_hoy = AHORA - AHORA % DIA;
    let todos: Vec<i64> = (0..15).map(|i| inicio_hoy + 1_000 + i * 60_000).collect();
    for ts in &todos {
        crear(&dir, *ts);
    }
    apply_retention_policy(&dir, AHORA).unwrap();
    assert_eq!(quedan(&dir), todos[3..].to_vec());
    // El manifiesto de lo borrado también se va; el de lo conservado se queda.
    assert!(!dir.join(format!("pos-{}.manifest.json", todos[0])).exists());
    assert!(dir
        .join(format!("pos-{}.manifest.json", todos[14]))
        .exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn de_dias_pasados_queda_el_ultimo_de_cada_dia() {
    let dir = carpeta("dias");
    let ayer = (AHORA - AHORA % DIA) - DIA;
    let (a, b, c) = (ayer + 1_000, ayer + 50_000, ayer - DIA + 9_000);
    for ts in [a, b, c] {
        crear(&dir, ts);
    }
    apply_retention_policy(&dir, AHORA).unwrap();
    assert_eq!(quedan(&dir), vec![c, b]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn de_semanas_pasadas_queda_uno_por_semana_y_lo_muy_viejo_se_borra() {
    let dir = carpeta("semanas");
    let hace_3_semanas = AHORA - 21 * DIA;
    let (a, b) = (hace_3_semanas, hace_3_semanas + 1_000);
    let muy_viejo = AHORA - 70 * DIA;
    for ts in [a, b, muy_viejo] {
        crear(&dir, ts);
    }
    apply_retention_policy(&dir, AHORA).unwrap();
    assert_eq!(quedan(&dir), vec![b]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn archivos_ajenos_no_se_tocan() {
    let dir = carpeta("ajenos");
    fs::write(dir.join("notas.txt"), b"hola").unwrap();
    fs::write(dir.join("pos-abc.db"), b"x").unwrap();
    crear(&dir, AHORA - 1_000);
    apply_retention_policy(&dir, AHORA).unwrap();
    assert!(dir.join("notas.txt").exists());
    assert!(dir.join("pos-abc.db").exists());
    let _ = fs::remove_dir_all(&dir);
}
