use std::fs;
use std::sync::Arc;

use pos_core::auth::{Actor, Role};
use pos_core::backup::{create_backup, recover_from_peer, restore_backup, BackupManifest};
use pos_core::clock::FixedClock;
use pos_core::ops::{self, ProductInput};
use pos_core::Store;

fn owner_actor() -> Actor {
    let now = pos_core::now_ms();
    Actor::new("usr-owner", "Dueño", Role::Owner, now).with_step_up(now)
}

fn cashier_actor() -> Actor {
    let now = pos_core::now_ms();
    Actor::new("usr-cajero", "Cajero", Role::Cashier, now)
}

fn sample_product(name: &str, barcode: &str) -> ProductInput {
    ProductInput {
        id: None,
        barcode: Some(barcode.to_string()),
        internal_code: None,
        name: name.to_string(),
        category: Some("Papeleria".to_string()),
        price_cents: 3500,
        cost_cents: Some(2000),
        unit: Some("pza".to_string()),
        stock_min_milli: Some(5000),
        active: Some(true),
        barcodes: None,
        initial_stock_milli: Some(10000),
        ..Default::default()
    }
}

// B10, R73
#[test]
fn respaldo_atomico_crea_archivo_y_manifiesto_con_sha256() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("original.db");
    let backups_dir = temp_dir.path().join("backups");
    let clock = Arc::new(FixedClock::new(1_700_000_000_000));

    let mut store = Store::open_with_clock(&db_path, "Tienda Central", clock).unwrap();
    let owner = owner_actor();

    ops::upsert_product(
        &owner,
        &mut store,
        sample_product("Cuaderno Profesional", "75010001"),
    )
    .unwrap();

    let backup_path = create_backup(&owner, &store, &backups_dir).unwrap();
    assert!(backup_path.exists());

    let manifest_path = backup_path.with_file_name(
        backup_path
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .replace(".db", ".manifest.json"),
    );
    assert!(manifest_path.exists());

    let manifest_content = fs::read_to_string(manifest_path).unwrap();
    let manifest: BackupManifest = serde_json::from_str(&manifest_content).unwrap();
    assert_eq!(manifest.device_id, store.device_id);
    assert_eq!(manifest.store_id, store.store_id);
    assert!(manifest.event_count > 0);
    assert!(!manifest.sha256.is_empty());
}

// B10, R74
#[test]
fn solo_dueno_puede_restaurar_y_cajero_es_rechazado() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("original.db");
    let backups_dir = temp_dir.path().join("backups");
    let restore_path = temp_dir.path().join("restored.db");
    let clock = Arc::new(FixedClock::new(1_700_000_000_000));

    let store = Store::open_with_clock(&db_path, "Tienda Central", clock.clone()).unwrap();
    let owner = owner_actor();
    let backup_path = create_backup(&owner, &store, &backups_dir).unwrap();

    let cashier = cashier_actor();
    let res = restore_backup(
        &cashier,
        &backup_path,
        &restore_path,
        "Caja Clon",
        clock.clone(),
    );
    assert!(res.is_err());
    let err = res.err().unwrap();
    assert!(err.to_string().contains("permiso denegado"));
}

// B10, R74
#[test]
fn restaurar_y_vender_no_crea_conflictos_al_sincronizar() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("original.db");
    let backups_dir = temp_dir.path().join("backups");
    let restored_path = temp_dir.path().join("restored.db");
    let clock_orig = Arc::new(FixedClock::new(1_700_000_000_000));

    let mut store_orig = Store::open_with_clock(&db_path, "PC Principal", clock_orig).unwrap();
    let owner = owner_actor();

    let val = ops::upsert_product(
        &owner,
        &mut store_orig,
        sample_product("Lapiz HB", "75010002"),
    )
    .unwrap();
    let prod_id = val["id"].as_str().unwrap();

    let backup_path = create_backup(&owner, &store_orig, &backups_dir).unwrap();

    // Restaurar en otra máquina
    let clock_restored = Arc::new(FixedClock::new(1_700_000_001_000));
    let mut store_restored = restore_backup(
        &owner,
        &backup_path,
        &restored_path,
        "Laptop Restaurada",
        clock_restored,
    )
    .unwrap();

    // R74, B10: la identidad debe ser nueva
    assert_ne!(store_orig.device_id, store_restored.device_id);
    assert_ne!(store_orig.short_code, store_restored.short_code);
    assert_eq!(store_orig.store_id, store_restored.store_id);

    // Ambas máquinas agregan stock independientemente después del respaldo
    ops::add_stock(
        &owner,
        &mut store_orig,
        prod_id,
        5000,
        "compra",
        "lote nuevo pc",
    )
    .unwrap();
    ops::add_stock(
        &owner,
        &mut store_restored,
        prod_id,
        3000,
        "compra",
        "lote nuevo laptop",
    )
    .unwrap();

    // Sincronizar: los eventos nuevos de la laptop no deben chocar en seq ni device_id
    let orig_new_events = store_orig
        .export_since(Some(&store_orig.device_id), 1, 100)
        .unwrap();
    let restored_new_events = store_restored
        .export_since(Some(&store_restored.device_id), 0, 100)
        .unwrap();

    let rep1 = store_restored.import_applied(&orig_new_events).unwrap();
    assert!(!rep1.is_empty());
    let conf1: i64 = store_restored
        .conn
        .query_row("SELECT COUNT(*) FROM event_conflicts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(conf1, 0);

    let rep2 = store_orig.import_applied(&restored_new_events).unwrap();
    assert!(!rep2.is_empty());
    let conf2: i64 = store_orig
        .conn
        .query_row("SELECT COUNT(*) FROM event_conflicts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(conf2, 0);

    assert_eq!(
        store_orig.state_hash().unwrap(),
        store_restored.state_hash().unwrap()
    );
}

// R74
#[test]
fn base_de_datos_danada_es_detectada_por_quick_check() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("corrupted.db");

    fs::write(&db_path, b"SQLite format 3\0\xFF\xFF\xFFbasura corrupta").unwrap();

    let clock = Arc::new(FixedClock::new(1_700_000_000_000));
    let res = Store::open_with_clock(&db_path, "PC Rota", clock);
    assert!(res.is_err());
    let err_str = res.err().unwrap().to_string();
    assert!(err_str.contains("Base de datos dañada") || err_str.contains("file is not a database"));
}

// B10, R74
#[test]
fn recuperar_desde_otro_equipo_da_el_mismo_estado() {
    let temp_dir = tempfile::tempdir().unwrap();
    let phone_path = temp_dir.path().join("phone.db");
    let recovered_pc_path = temp_dir.path().join("recovered_pc.db");
    let clock = Arc::new(FixedClock::new(1_700_000_000_000));

    let mut phone_store = Store::open_with_clock(&phone_path, "iPhone", clock.clone()).unwrap();
    let owner = owner_actor();

    ops::upsert_product(
        &owner,
        &mut phone_store,
        sample_product("Borrador", "75010003"),
    )
    .unwrap();
    let all_events = phone_store.export_since(None, 0, 10000).unwrap();

    let recovered_store = recover_from_peer(
        &owner,
        &phone_store.store_id,
        "PC Recuperada",
        &recovered_pc_path,
        &all_events,
        clock,
    )
    .unwrap();

    assert_eq!(
        phone_store.state_hash().unwrap(),
        recovered_store.state_hash().unwrap()
    );
}
