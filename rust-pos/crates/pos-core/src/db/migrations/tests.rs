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
        "promotion_deletes",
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

// R38: la migración M007 recupera del log los cierres sin conteo que la tabla vieja descartó.
#[test]
fn la_migracion_recupera_los_cierres_sin_conteo_perdidos() {
    let conn = Connection::open_in_memory().unwrap();
    for (_, sql) in &MIGRATIONS[..6] {
        conn.execute_batch(sql).unwrap();
    }
    conn.pragma_update(None, "user_version", 6).unwrap();
    conn.execute(
        "INSERT INTO cash_sessions (id, device_id, opened_at, opening_cents, note)
         VALUES ('S1', 'D1', 100, 5000, '')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO events (id, device_id, store_id, seq, hlc, kind, schema_ver, actor_id,
                             payload, prev_hash, hash, created_at, applied)
         VALUES ('E1', 'D1', 'T1', 1, '0001', 'cash.closed', 2, 'U1',
                 '{\"session_id\":\"S1\",\"closed_by\":\"U1\",\"closed_at\":900,\"declared_cents\":null,\"expected_cents\":7000,\"difference_cents\":0,\"note\":\"sin contar\"}',
                 '', 'h1', 900, 1)",
        [],
    )
    .unwrap();

    migrate(&conn).unwrap();

    let (declared, expected, closed_at): (Option<i64>, i64, i64) = conn
        .query_row(
            "SELECT declared_cents, expected_cents, closed_at FROM cash_closes WHERE session_id = 'S1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(declared, None);
    assert_eq!(expected, 7000);
    assert_eq!(closed_at, 900);
}

// M008: ningún índice repite las columnas de otro ni es su prefijo; los nuevos existen.
#[test]
fn ningun_indice_repite_a_otro_ni_es_su_prefijo() {
    let conn = Connection::open_in_memory().unwrap();
    migrate(&conn).unwrap();

    let mut stmt = conn
        .prepare(
            "SELECT m.tbl_name, m.name,
                    (SELECT group_concat(name, ',') FROM pragma_index_info(m.name))
             FROM sqlite_master m
             WHERE m.type = 'index' AND m.sql IS NOT NULL AND m.sql NOT LIKE '%UNIQUE%'",
        )
        .unwrap();
    let indices: Vec<(String, String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(|row| row.unwrap())
        .collect();

    for (table, name, cols) in &indices {
        for (other_table, other, other_cols) in &indices {
            if name == other || table != other_table {
                continue;
            }
            let covered = other_cols == cols || other_cols.starts_with(&format!("{cols},"));
            assert!(
                !covered,
                "{name}({cols}) sobra: lo cubre {other}({other_cols})"
            );
        }
    }
    for wanted in ["ix_credits_sale", "ix_credit_adj_customer"] {
        assert!(
            indices.iter().any(|(_, name, _)| name == wanted),
            "falta el índice {wanted}"
        );
    }
}
