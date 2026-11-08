//! Pruebas del módulo.

use super::*;

#[test]
fn base_vacia_aplica_migraciones_y_deja_user_version_uno() {
    let conn = Connection::open_in_memory().unwrap();
    let initial: u32 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(initial, 0);

    migrate(&conn).unwrap();

    let final_ver: u32 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(final_ver, MIGRATIONS.len() as u32);
}

#[test]
fn aplicar_migraciones_dos_veces_es_idempotente() {
    let conn = Connection::open_in_memory().unwrap();
    migrate(&conn).unwrap();
    let first_ver: u32 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();

    // Segunda llamada no debe fallar ni alterar versión
    migrate(&conn).unwrap();
    let second_ver: u32 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();

    assert_eq!(first_ver, MIGRATIONS.len() as u32);
    assert_eq!(second_ver, MIGRATIONS.len() as u32);
}

#[test]
fn tablas_v2_fueron_creadas_correctamente() {
    let conn = Connection::open_in_memory().unwrap();
    migrate(&conn).unwrap();

    let tables = [
        "meta",
        "events",
        "event_conflicts",
        "products",
        "product_barcodes",
        "product_fields_hlc",
        "units",
        "price_changes",
        "price_schedules",
        "stock_moves",
        "customers",
        "sales",
        "sale_items",
        "sale_payments",
        "sale_cancellations",
        "sale_refunds",
        "sale_refund_lines",
        "credits",
        "credit_installments",
        "credit_payments",
        "credit_adjustments",
        "cash_sessions",
        "cash_closes",
        "cash_moves",
        "expenses",
        "users",
        "sessions_log",
        "device_revocations",
        "quarantine",
        "settings",
        "peers",
        "orders",
        "order_items",
        "order_deposits",
        "order_ready",
        "order_deliveries",
        "order_cancellations",
        "promotions",
        "promotion_products",
        "promotion_ends",
        "promotion_updates",
        "customer_special_prices",
        "expense_voids",
        "price_schedule_cancellations",
        "barcode_removals",
        "code_conflict_resolutions",
        "session_ends",
        "user_fields_hlc",
        "quarantine_resolutions",
    ];

    for table in tables {
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type IN ('table', 'view') AND name = ?1",
                [table],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1, "La tabla o vista {} debe existir", table);
    }
}

#[test]
fn indices_rendimiento_ts6_existen() {
    let conn = Connection::open_in_memory().unwrap();
    migrate(&conn).unwrap();

    let indices = [
        "idx_sales_customer",
        "idx_stock_moves_prod_hlc",
        "idx_price_changes_prod_hlc",
        "idx_sale_payments_sale",
    ];
    for idx in indices {
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = ?1",
                [idx],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1, "El índice {} debe existir", idx);
    }
}
