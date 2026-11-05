//! Pruebas contra el `PDVDATA.FDB` real de Eleventa. Están marcadas `#[ignore]` (R72):
//! se corren con `ELEVENTA_FDB=<ruta> cargo test -p pos-import -- --ignored --nocapture`.
//! Sólo imprimen nombres de tablas y conteos; nunca filas.

use pos_import::fdb::{FdbFile, Value};

fn ruta() -> Option<String> {
    std::env::var("ELEVENTA_FDB")
        .ok()
        .filter(|p| std::path::Path::new(p).exists())
}

fn abrir() -> Option<FdbFile> {
    let path = ruta()?;
    match FdbFile::open(&path) {
        Ok(f) => Some(f),
        Err(e) => panic!("no se pudo abrir el FDB real: {e}"),
    }
}

#[test]
#[ignore = "requiere ELEVENTA_FDB con el PDVDATA.FDB real"]
fn cuenta_tablas_y_filas_del_fdb_real() {
    let Some(db) = abrir() else {
        panic!("define ELEVENTA_FDB con la ruta a PDVDATA.FDB");
    };
    assert_eq!((db.ods_major, db.ods_minor), (11, 0));
    let tablas = db.list_tables().unwrap_or_default();
    assert_eq!(tablas.len(), 77, "número de tablas");
    let mut total = 0usize;
    for tabla in &tablas {
        let n = db.row_count(tabla).unwrap_or(usize::MAX);
        println!("{tabla} {n}");
        total += n;
    }
    assert_eq!(total, 28_337, "filas totales");
    assert_eq!(db.row_count("VENTATICKETS").ok(), Some(2_945));
}

#[test]
#[ignore = "requiere ELEVENTA_FDB con el PDVDATA.FDB real"]
fn lee_medidas_y_decimales_exactos() {
    let Some(db) = abrir() else {
        panic!("define ELEVENTA_FDB con la ruta a PDVDATA.FDB");
    };
    let (columnas, filas) = db.read_table("MEDIDAS").unwrap_or_default();
    assert_eq!(
        columnas,
        [
            "ID",
            "UNIDAD_ENTEROS",
            "UNIDAD_FRACCIONES",
            "FACTOR",
            "ACTIVO"
        ]
    );
    assert_eq!(filas.len(), 6);

    let (columnas, filas) = db.read_table("PRODUCTOS").unwrap_or_default();
    let pos = columnas.iter().position(|c| c == "PVENTA");
    let mut suma = 0i64;
    for fila in &filas {
        match pos.and_then(|i| fila.get(i)) {
            Some(Value::Decimal {
                mantissa,
                scale: -4,
            }) => suma += mantissa,
            otro => panic!("PVENTA no es Decimal con escala -4: {otro:?}"),
        }
    }
    assert_eq!(suma, 1_202_922_500, "suma de PVENTA en 1/10 000");
}

#[test]
#[ignore = "requiere ELEVENTA_FDB con el PDVDATA.FDB real"]
fn archivo_mutado_nunca_entra_en_panico() {
    let Some(ruta) = ruta() else {
        panic!("define ELEVENTA_FDB con la ruta a PDVDATA.FDB");
    };
    let original = std::fs::read(&ruta).unwrap_or_default();
    let mut semilla: u64 = 0x9E37_79B9_7F4A_7C15;
    for _ in 0..60 {
        let mut datos = original.clone();
        for _ in 0..16 {
            semilla = semilla
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let pos = (semilla >> 33) as usize % datos.len();
            if let Some(b) = datos.get_mut(pos) {
                *b = (semilla >> 17) as u8;
            }
        }
        if let Ok(db) = FdbFile::from_bytes(&ruta, datos) {
            let _ = db.list_tables();
            let _ = db.read_table("PRODUCTOS");
            let _ = db.primary_keys();
            let _ = db.generators();
        }
    }
}
