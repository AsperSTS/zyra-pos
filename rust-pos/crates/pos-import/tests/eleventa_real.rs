//! Paridad del catálogo y la historia contra el `PDVDATA.FDB` real y `zyra_ref.db`.
//! `#[ignore]` (R72): solo imprime conteos y totales.
//! Se corre con:
//! `ELEVENTA_FDB=<ruta> cargo test -p pos-import --test eleventa_real -- --ignored --nocapture`

use pos_core::Store;
use pos_import::eleventa::{import_catalog_file, import_eleventa};
use pos_import::fdb::FdbFile;

fn ruta() -> Option<String> {
    std::env::var("ELEVENTA_FDB")
        .ok()
        .filter(|p| std::path::Path::new(p).exists())
}

#[test]
#[ignore = "requiere ELEVENTA_FDB con el PDVDATA.FDB real"]
fn catalogo_cuadra_con_zyra_ref() {
    let Some(path) = ruta() else {
        panic!("define ELEVENTA_FDB con la ruta a PDVDATA.FDB");
    };
    let db = FdbFile::open(&path).unwrap_or_else(|e| panic!("abrir FDB: {e}"));
    let mut store = Store::open_memory("paridad-catalogo").unwrap_or_else(|e| panic!("store: {e}"));
    let report = import_catalog_file(&db, &mut store).unwrap_or_else(|e| panic!("importar: {e}"));
    println!("{report:?}");

    let count = |sql: &str| -> i64 { store.conn.query_row(sql, [], |r| r.get(0)).unwrap_or(-1) };
    assert_eq!(count("SELECT COUNT(*) FROM products"), 635);
    assert_eq!(count("SELECT SUM(price_cents) FROM products"), 12_029_225);
    assert_eq!(
        count("SELECT COUNT(*) FROM products WHERE cost_cents IS NULL"),
        1
    );
    assert_eq!(
        count("SELECT COALESCE(SUM(delta_milli),0) FROM stock_moves"),
        1_705_000
    );

    let zyra = rusqlite::Connection::open_with_flags(
        std::path::Path::new(&path).with_file_name("zyra_ref.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap_or_else(|e| panic!("abrir zyra_ref.db: {e}"));

    let fila =
        |sql: &str, conn: &rusqlite::Connection| -> Vec<(String, String, i64, Option<i64>)> {
            let mut st = conn.prepare(sql).unwrap_or_else(|e| panic!("{e}"));
            let rows = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .unwrap_or_else(|e| panic!("{e}"));
            let mut v: Vec<_> = rows.filter_map(Result::ok).collect();
            v.sort();
            v
        };
    let ours = fila(
        "SELECT barcode, name, price_cents, cost_cents FROM products",
        &store.conn,
    );
    let theirs = fila(
        "SELECT barcode, name, sale_price, cost_price FROM products",
        &zyra,
    );
    let diferentes = ours
        .iter()
        .zip(theirs.iter())
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(ours.len(), theirs.len());
    assert_eq!(diferentes, 0, "el catálogo no es idéntico a zyra_ref.db");

    let saldo = |sql: &str, conn: &rusqlite::Connection| -> Vec<(String, i64)> {
        let mut st = conn.prepare(sql).unwrap_or_else(|e| panic!("{e}"));
        let rows = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap_or_else(|e| panic!("{e}"));
        let mut v: Vec<_> = rows.filter_map(Result::ok).collect();
        v.sort();
        v
    };
    let ours = saldo(
        "SELECT p.barcode, COALESCE(SUM(m.delta_milli), 0) FROM products p LEFT JOIN stock_moves m ON m.product_id = p.id GROUP BY p.barcode",
        &store.conn,
    );
    let theirs = saldo("SELECT barcode, stock FROM products", &zyra);
    let stock_distinto = ours
        .iter()
        .zip(theirs.iter())
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(ours.len(), theirs.len());
    assert_eq!(
        stock_distinto, 0,
        "las existencias no cuadran con zyra_ref.db"
    );
}

#[test]
#[ignore = "requiere ELEVENTA_FDB con el PDVDATA.FDB real"]
fn importacion_completa_cuadra_con_zyra_ref() {
    let Some(path) = ruta() else {
        panic!("define ELEVENTA_FDB con la ruta a PDVDATA.FDB");
    };
    let tmp_dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let target_db = tmp_dir.path().join("zyra_importada.sqlite");
    let report_txt = tmp_dir.path().join("reporte.txt");

    let report = import_eleventa(&path, &target_db, Some(&report_txt))
        .unwrap_or_else(|e| panic!("import_eleventa: {e}"));

    println!("{}", report.text());
    assert!(report.ok(), "La conciliación de import_eleventa falló");

    let zyra = rusqlite::Connection::open_with_flags(
        std::path::Path::new(&path).with_file_name("zyra_ref.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap_or_else(|e| panic!("abrir zyra_ref.db: {e}"));

    let ours_conn = rusqlite::Connection::open_with_flags(
        &target_db,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap_or_else(|e| panic!("abrir target_db: {e}"));

    let count = |sql: &str, conn: &rusqlite::Connection| -> i64 {
        conn.query_row(sql, [], |r| r.get(0)).unwrap_or(-1)
    };

    // Paridad 1: Número de productos
    assert_eq!(count("SELECT COUNT(*) FROM products", &ours_conn), 635);
    assert_eq!(
        count("SELECT COUNT(*) FROM products", &ours_conn),
        count("SELECT COUNT(*) FROM products", &zyra)
    );

    // Paridad 2: Número de clientes (0 en zyra_ref.db)
    assert_eq!(count("SELECT COUNT(*) FROM customers", &ours_conn), 0);
    assert_eq!(
        count("SELECT COUNT(*) FROM customers", &ours_conn),
        count("SELECT COUNT(*) FROM customers", &zyra)
    );

    // Paridad 3: Ventas importadas (cerradas + canceladas = 2944)
    assert_eq!(count("SELECT COUNT(*) FROM sales", &ours_conn), 2944);
    assert_eq!(
        count("SELECT COUNT(*) FROM sales", &ours_conn),
        count("SELECT COUNT(*) FROM sales", &zyra)
    );

    // Paridad 4: Total vendido por mes (idéntico en cada mes a zyra_ref.db)
    let monthly_sales = |conn: &rusqlite::Connection, is_ours: bool| -> Vec<(String, i64, i64)> {
        let sql = if is_ours {
            "SELECT strftime('%Y-%m', datetime(created_at/1000, 'unixepoch')) as m, COUNT(*), SUM(total_cents)
             FROM sales WHERE id NOT IN (SELECT sale_id FROM sale_cancellations)
             GROUP BY m ORDER BY m"
        } else {
            "SELECT strftime('%Y-%m', date) as m, COUNT(*), SUM(total)
             FROM sales WHERE status='cerrada'
             GROUP BY m ORDER BY m"
        };
        let mut st = conn.prepare(sql).unwrap_or_else(|e| panic!("{e}"));
        let rows = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap_or_else(|e| panic!("{e}"));
        let mut v: Vec<_> = rows.filter_map(Result::ok).collect();
        v.sort();
        v
    };

    let ours_months = monthly_sales(&ours_conn, true);
    let theirs_months = monthly_sales(&zyra, false);
    assert_eq!(ours_months.len(), theirs_months.len());
    let diff_months = ours_months
        .iter()
        .zip(theirs_months.iter())
        .filter(|(a, b)| a != b)
        .count();
    println!(
        "meses de venta distintos a Zyra: {diff_months} de {}",
        theirs_months.len()
    );
    assert_eq!(
        diff_months, 0,
        "las ventas mensuales no cuadran con zyra_ref.db"
    );

    // Paridad 5: Stock por producto (SUM(delta_milli) vs stock de zyra_ref.db)
    let saldo = |sql: &str, conn: &rusqlite::Connection| -> Vec<(String, i64)> {
        let mut st = conn.prepare(sql).unwrap_or_else(|e| panic!("{e}"));
        let rows = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap_or_else(|e| panic!("{e}"));
        let mut v: Vec<_> = rows.filter_map(Result::ok).collect();
        v.sort();
        v
    };
    let ours_stock = saldo(
        "SELECT p.barcode, COALESCE(SUM(m.delta_milli), 0) FROM products p LEFT JOIN stock_moves m ON m.product_id = p.id GROUP BY p.barcode",
        &ours_conn,
    );
    let theirs_stock = saldo("SELECT barcode, stock FROM products", &zyra);
    let stock_distinto = ours_stock
        .iter()
        .zip(theirs_stock.iter())
        .filter(|(a, b)| a != b)
        .count();
    println!(
        "existencias por producto distintas a Zyra: {stock_distinto} de {}",
        theirs_stock.len()
    );
    assert_eq!(
        stock_distinto, 0,
        "el stock por producto no cuadra con zyra_ref.db"
    );
}
