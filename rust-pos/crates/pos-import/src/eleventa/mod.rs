//! Migración desde Eleventa (T5.2b): catálogo, ventas, turnos y arqueos hacia eventos v2 de `pos-core`.

pub mod anonymize;
pub mod catalog;
pub mod changes;
pub mod controls;
pub mod convert;
pub mod normalize;
mod open_shifts;
pub mod report;
pub mod sales;
pub mod source;

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use pos_core::{CoreError, FixedClock, Result, Store};
use sha2::{Digest, Sha256};

use self::changes::ChangesTracker;
use self::controls::{run_controls, ControlInputs};
pub use self::report::{Control, ImportReport};
use crate::fdb::FdbFile;

/// Importa departamentos, productos y saldos del `PDVDATA.FDB` a `store` (compatibilidad catálogo).
pub fn import_catalog_file(db: &FdbFile, store: &mut Store) -> Result<catalog::CatalogReport> {
    let fail = |e: crate::fdb::FdbError| CoreError::msg(e.to_string());
    let depts = source::departments(db).map_err(fail)?;
    let products = source::products(db).map_err(fail)?;
    let balances = source::balances(db).map_err(fail)?;
    let mut changes = ChangesTracker::default();
    ChangesTracker::init_table(&store.conn)?;
    let category_of = catalog::map_categories(&store.conn, &depts, &mut changes)?;
    let uncancelled = HashMap::new();
    let clock = Arc::new(FixedClock::new(1_680_782_000_000));
    catalog::import_products(
        store,
        &clock,
        &products,
        &balances,
        &category_of,
        &HashMap::new(),
        &uncancelled,
        &mut changes,
    )?;
    Ok(catalog::CatalogReport {
        products: products.len(),
        initial_stock_events: balances
            .iter()
            .filter(|b| b.quantity.unwrap_or(0.0) > 0.0)
            .count(),
        negative_stock_events: balances
            .iter()
            .filter(|b| b.quantity.unwrap_or(0.0) < 0.0)
            .count(),
        barcodes_fixed: changes
            .counts
            .get("codigo_sin_espacios_ni_guiones")
            .copied()
            .unwrap_or(0)
            + changes
                .counts
                .get("codigo_repetido_o_vacio")
                .copied()
                .unwrap_or(0),
        cost_unknown: changes
            .counts
            .get("costo_cero_es_desconocido")
            .copied()
            .unwrap_or(0),
        departments_merged: changes
            .counts
            .get("departamento_repetido_unido")
            .copied()
            .unwrap_or(0),
    })
}

/// Importa las tablas de un `FdbFile` ya abierto dentro de un `Store` existente.
pub fn import_eleventa_into_store(db: &FdbFile, store: &mut Store) -> Result<usize> {
    let src = load_sources(db)?;
    let clock = Arc::new(FixedClock::new(0));
    let mut changes = ChangesTracker::default();
    ChangesTracker::init_table(&store.conn)?;
    convert::convert_all(db, &src, store, &clock, &mut changes, &|_, _| {})?;
    Ok(src.prods.len())
}
pub fn import_eleventa(
    fdb_path: impl AsRef<Path>,
    target_path: impl AsRef<Path>,
    report_path: Option<impl AsRef<Path>>,
) -> Result<ImportReport> {
    import_eleventa_progress(fdb_path, target_path, report_path, |_, _| {})
}

fn validate_paths(fdb_p: &Path, target_p: &Path) -> Result<()> {
    if !fdb_p.exists() {
        return Err(CoreError::msg(format!(
            "el archivo origen no existe: {}",
            fdb_p.display()
        )));
    }
    if target_p.exists() {
        return Err(CoreError::msg(format!(
            "el archivo destino ya existe: {}",
            target_p.display()
        )));
    }
    if let Some(parent) = target_p.parent() {
        fs::create_dir_all(parent).map_err(|e| CoreError::msg(e.to_string()))?;
    }
    Ok(())
}

fn prepare_fdb(fdb_p: &Path, temp_copy: &Path) -> Result<(String, u64)> {
    let fdb_bytes = fs::read(fdb_p).map_err(|e| CoreError::msg(e.to_string()))?;
    let mut hasher = Sha256::new();
    hasher.update(&fdb_bytes);
    let sha256 = hex::encode(hasher.finalize());
    let size = fdb_bytes.len() as u64;
    fs::write(temp_copy, &fdb_bytes).map_err(|e| CoreError::msg(e.to_string()))?;
    Ok((sha256, size))
}

pub(crate) struct SourceData {
    pub(crate) prods: Vec<source::Product>,
    pub(crate) bals: Vec<source::Balance>,
    pub(crate) sales: Vec<source::SaleTicket>,
    pub(crate) articles: Vec<source::SaleTicketArticle>,
    pub(crate) shifts: Vec<source::Shift>,
    pub(crate) refunds: Vec<source::Refund>,
    pub(crate) history: Vec<source::StockHistory>,
    pub(crate) moves: Vec<source::CashMovement>,
    /// Importación sin datos personales (R72): ver `anonymize`.
    pub(crate) anonymous: bool,
}

fn load_sources(db: &FdbFile) -> Result<SourceData> {
    let fail = |e: crate::fdb::FdbError| CoreError::msg(e.to_string());
    Ok(SourceData {
        prods: source::products(db).map_err(fail)?,
        bals: source::balances(db).map_err(fail)?,
        sales: source::sales(db).map_err(fail)?,
        articles: source::sale_articles(db).map_err(fail)?,
        shifts: source::shifts(db).map_err(fail)?,
        refunds: source::refunds(db).map_err(fail)?,
        history: source::stock_history(db).map_err(fail)?,
        moves: source::cash_movements(db).map_err(fail)?,
        anonymous: false,
    })
}

fn count_out_rows(conn: &rusqlite::Connection) -> HashMap<String, usize> {
    let mut rows_out = HashMap::new();
    for table in &[
        "products",
        "sales",
        "sale_items",
        "cash_sessions",
        "cash_moves",
        "sale_refunds",
        "stock_moves",
        "legacy_generators",
    ] {
        let count: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap_or(0);
        rows_out.insert(table.to_string(), count as usize);
    }
    rows_out
}

struct ReconcileOutput {
    controls: Vec<Control>,
    rows_in: HashMap<String, usize>,
    rows_out: HashMap<String, usize>,
    notes: Vec<String>,
}

fn reconcile_import(
    conn: &rusqlite::Connection,
    db: &FdbFile,
    src: &SourceData,
) -> Result<ReconcileOutput> {
    let mut notes = Vec::new();
    let faltantes_count = src
        .moves
        .iter()
        .filter(|m| {
            m.description
                .to_lowercase()
                .starts_with("efectivo faltante")
        })
        .count();

    let inputs = ControlInputs {
        products: &src.prods,
        balances: &src.bals,
        sales: &src.sales,
        articles: &src.articles,
        shifts: &src.shifts,
        refunds: &src.refunds,
        history: &src.history,
        faltantes_count,
    };

    let controls = run_controls(conn, db, &inputs, &mut notes)?;
    let rows_out = count_out_rows(conn);

    let mut rows_in = HashMap::new();
    rows_in.insert("PRODUCTOS".into(), src.prods.len());
    rows_in.insert("INVENTARIO_BALANCES".into(), src.bals.len());
    rows_in.insert("VENTATICKETS".into(), src.sales.len());
    rows_in.insert("VENTATICKETS_ARTICULOS".into(), src.articles.len());
    rows_in.insert("TURNOS".into(), src.shifts.len());
    rows_in.insert("CORTE_MOVIMIENTOS".into(), src.moves.len());
    rows_in.insert("DEVOLUCIONES".into(), src.refunds.len());

    Ok(ReconcileOutput {
        controls,
        rows_in,
        rows_out,
        notes,
    })
}

fn execute_conversion(
    db: &FdbFile,
    src: &SourceData,
    partial_p: &Path,
    progress: &impl Fn(f32, &str),
) -> Result<(Store, ChangesTracker)> {
    let clock = Arc::new(FixedClock::new(0));
    let mut store = Store::open_with_clock(partial_p, "Zyra", clock.clone())?;
    let mut changes = ChangesTracker::default();
    ChangesTracker::init_table(&store.conn)?;
    convert::convert_all(db, src, &mut store, &clock, &mut changes, progress)?;
    Ok((store, changes))
}

fn open_source_fdb(
    fdb_p: &Path,
    target_p: &Path,
    progress: &impl Fn(f32, &str),
) -> Result<(String, u64, std::path::PathBuf, String, FdbFile)> {
    progress(0.01, "Copiando archivo FDB y calculando SHA-256");
    let temp_copy = target_p.with_file_name(format!("tmp-{}.fdb", std::process::id()));
    let (sha256, size) = prepare_fdb(fdb_p, &temp_copy)?;

    let db = FdbFile::open(&temp_copy).map_err(|e| {
        let _ = fs::remove_file(&temp_copy);
        CoreError::msg(e.to_string())
    })?;
    let ods = format!("{}.{}", db.ods_major, db.ods_minor);
    Ok((sha256, size, temp_copy, ods, db))
}

fn finalize_target(
    partial_p: &Path,
    target_p: &Path,
    report: &ImportReport,
    report_path: Option<impl AsRef<Path>>,
) -> Result<()> {
    fs::rename(partial_p, target_p).map_err(|e| {
        let _ = fs::remove_file(partial_p);
        CoreError::msg(e.to_string())
    })?;
    if let Some(rep_p) = report_path {
        let _ = fs::write(rep_p.as_ref(), report.text());
    }
    Ok(())
}

/// Borra los archivos temporales de una importación que falló (si ya no existen, no pasa nada).
fn discard(paths: &[&Path]) {
    for path in paths {
        let _ = fs::remove_file(path);
    }
}

/// Importa con seguimiento de progreso con un callback `progress(fraccion, mensaje)`.
pub fn import_eleventa_progress(
    fdb_path: impl AsRef<Path>,
    target_path: impl AsRef<Path>,
    report_path: Option<impl AsRef<Path>>,
    progress: impl Fn(f32, &str),
) -> Result<ImportReport> {
    import_eleventa_with(fdb_path, target_path, report_path, false, progress)
}

/// Igual que `import_eleventa_progress`; con `anonymous` la base queda sin nombres de
/// personas ni texto libre (R72), para desarrollo y capturas.
pub fn import_eleventa_with(
    fdb_path: impl AsRef<Path>,
    target_path: impl AsRef<Path>,
    report_path: Option<impl AsRef<Path>>,
    anonymous: bool,
    progress: impl Fn(f32, &str),
) -> Result<ImportReport> {
    let (fdb_p, target_p) = (fdb_path.as_ref(), target_path.as_ref());
    validate_paths(fdb_p, target_p)?;

    let (sha256, size, temp_copy, ods, db) = open_source_fdb(fdb_p, target_p, &progress)?;
    let mut src = load_sources(&db).inspect_err(|_| discard(&[&temp_copy]))?;
    if anonymous {
        anonymize::scrub(&mut src);
    }

    let partial_p = target_p.with_file_name(format!("partial-{}.sqlite", std::process::id()));
    let _ = fs::remove_file(&partial_p);

    let (store, changes) = execute_conversion(&db, &src, &partial_p, &progress)
        .inspect_err(|_| discard(&[&temp_copy, &partial_p]))?;

    progress(0.95, "Calculando controles de conciliación");
    let rec = reconcile_import(&store.conn, &db, &src)
        .inspect_err(|_| discard(&[&temp_copy, &partial_p]))?;

    let report = ImportReport {
        source_name: fdb_p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("PDVDATA.FDB")
            .to_string(),
        sha256,
        size,
        ods,
        rows_in: rec.rows_in,
        rows_out: rec.rows_out,
        controls: rec.controls,
        changes: changes.counts,
        notes: rec.notes,
    };

    let _ = fs::remove_file(&temp_copy);
    drop(store);
    finalize_target(&partial_p, target_p, &report, report_path)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn importador_falla_si_origen_no_existe() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("nueva.sqlite");
        let result = import_eleventa("archivo_inexistente.fdb", &target, None::<&Path>);
        assert!(result.is_err());
        assert!(!target.exists());
    }

    #[test]
    fn importador_falla_si_destino_ya_existe() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("fuente.fdb");
        fs::write(&source, b"test").unwrap();
        let target = tmp.path().join("ya_existe.sqlite");
        fs::write(&target, b"test").unwrap();

        let result = import_eleventa(&source, &target, None::<&Path>);
        assert!(result.is_err());
        let err_msg = result.unwrap_err().to_string();
        assert!(err_msg.contains("ya existe"));
    }
}
