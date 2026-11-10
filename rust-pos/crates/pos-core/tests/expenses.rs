//! Pruebas de integración para gastos del negocio (T2.7).

use pos_core::auth::{Actor, Role};
use pos_core::now_ms;
use pos_core::ops::expenses::{add_expense, delete_expense, ExpenseInput};
use pos_core::queries::expenses::{list_expenses, month_summary, ymd_to_unix_ms};
use pos_core::store::Store;

fn actor_owner() -> Actor {
    let now = now_ms();
    Actor::new("u-owner", "Dueño", Role::Owner, now).with_step_up(now + 3_600_000)
}

fn actor_cashier() -> Actor {
    let now = now_ms();
    Actor::new("u-cashier", "Cajero", Role::Cashier, now)
}

#[test]
fn registrar_un_gasto_guarda_en_mayusculas() {
    let actor = actor_owner();
    let mut store = Store::open_memory("Caja").unwrap();

    let res = add_expense(
        &actor,
        &mut store,
        ExpenseInput {
            description: "luz".to_string(),
            amount_cents: 35_000,
            category: Some("Servicios".to_string()),
            recipient: None,
        },
    )
    .unwrap();

    let id = res["expenseId"].as_str().unwrap();
    let rows = list_expenses(&store.conn, None, None, None, 100).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["id"], id);
    assert_eq!(rows[0]["description"], "LUZ"); // catálogo en mayúsculas
    assert_eq!(rows[0]["amountCents"], 35_000);
    assert_eq!(rows[0]["category"], "Servicios");
}

#[test]
fn el_cajero_no_puede_registrar_ni_borrar_gastos() {
    let owner = actor_owner();
    let cashier = actor_cashier();
    let mut store = Store::open_memory("Caja").unwrap();

    // Cajero intenta registrar gasto -> denegado
    let err_add = add_expense(
        &cashier,
        &mut store,
        ExpenseInput {
            description: "RETIRO".to_string(),
            amount_cents: 50_000,
            category: None,
            recipient: None,
        },
    );
    assert!(err_add.is_err());

    // Dueño registra un gasto
    let created = add_expense(
        &owner,
        &mut store,
        ExpenseInput {
            description: "RENTA".to_string(),
            amount_cents: 350_000,
            category: Some("Renta".to_string()),
            recipient: None,
        },
    )
    .unwrap();
    let id = created["expenseId"].as_str().unwrap();

    // Cajero intenta borrarlo -> denegado
    let err_del = delete_expense(&cashier, &mut store, id, None);
    assert!(err_del.is_err());
}

#[test]
fn borrar_un_gasto_deja_rastro_y_lo_excluye_de_la_lista() {
    let actor = actor_owner();
    let mut store = Store::open_memory("Caja").unwrap();

    let created = add_expense(
        &actor,
        &mut store,
        ExpenseInput {
            description: "COMPRA DE BOLSAS".to_string(),
            amount_cents: 12_000,
            category: Some("Compras".to_string()),
            recipient: None,
        },
    )
    .unwrap();
    let id = created["expenseId"].as_str().unwrap();

    delete_expense(
        &actor,
        &mut store,
        id,
        Some("Se duplicó por error".to_string()),
    )
    .unwrap();

    // Ya no aparece en lista de activos
    let rows = list_expenses(&store.conn, None, None, None, 100).unwrap();
    assert_eq!(rows.len(), 0);

    // Pero en el log de eventos quedó la constancia inmutable
    let events = store.export_since(None, 0, 100).unwrap();
    let voided = events
        .iter()
        .find(|e| e.kind == "expense.voided")
        .expect("evento expense.voided en bitácora");
    assert_eq!(voided.payload["expense_id"], id);
    assert_eq!(voided.payload["description"], "COMPRA DE BOLSAS");
    assert_eq!(voided.payload["amount_cents"], 12_000);
}

#[test]
fn borrar_un_gasto_que_no_existe_da_error() {
    let actor = actor_owner();
    let mut store = Store::open_memory("Caja").unwrap();

    let err = delete_expense(&actor, &mut store, "exp_no_existe", None);
    assert!(err.is_err());
    assert!(err.unwrap_err().to_string().contains("ya no existe"));
}

#[test]
fn categoria_desconocida_cae_en_otro() {
    let actor = actor_owner();
    let mut store = Store::open_memory("Caja").unwrap();

    let res = add_expense(
        &actor,
        &mut store,
        ExpenseInput {
            description: "ALGO".to_string(),
            amount_cents: 1_000,
            category: Some("Inventada".to_string()),
            recipient: None,
        },
    )
    .unwrap();

    let rows = list_expenses(&store.conn, None, None, None, 100).unwrap();
    assert_eq!(rows[0]["category"], "Otro");
    assert_eq!(res["category"], "Otro");
}

#[test]
fn el_monto_debe_ser_positivo() {
    let actor = actor_owner();
    let mut store = Store::open_memory("Caja").unwrap();

    let err = add_expense(
        &actor,
        &mut store,
        ExpenseInput {
            description: "ALGO".to_string(),
            amount_cents: 0,
            category: None,
            recipient: None,
        },
    );
    assert!(err.is_err());
    assert!(err.unwrap_err().to_string().contains("mayor a cero"));
}

#[test]
fn resumen_del_mes_con_desglose_y_comparativa() {
    let store = Store::open_memory("Caja").unwrap();

    // 2 de septiembre 2026: Renta $3,500.00
    let t_sep2 = ymd_to_unix_ms(2026, 9, 2);
    store
        .conn
        .execute(
            "INSERT INTO expenses (id, category, amount_cents, description, voided, created_at, device_id)
             VALUES ('e1', 'Renta', 350000, 'RENTA', 0, ?1, 'pc')",
            rusqlite::params![t_sep2],
        )
        .unwrap();

    // 10 de septiembre 2026: Servicios $400.00
    let t_sep10 = ymd_to_unix_ms(2026, 9, 10);
    store
        .conn
        .execute(
            "INSERT INTO expenses (id, category, amount_cents, description, voided, created_at, device_id)
             VALUES ('e2', 'Servicios', 40000, 'LUZ', 0, ?1, 'pc')",
            rusqlite::params![t_sep10],
        )
        .unwrap();

    // 15 de septiembre 2026: Servicios $100.00
    let t_sep15 = ymd_to_unix_ms(2026, 9, 15);
    store
        .conn
        .execute(
            "INSERT INTO expenses (id, category, amount_cents, description, voided, created_at, device_id)
             VALUES ('e3', 'Servicios', 10000, 'AGUA', 0, ?1, 'pc')",
            rusqlite::params![t_sep15],
        )
        .unwrap();

    // 20 de agosto 2026 (mes pasado): Renta $2,000.00
    let t_ago20 = ymd_to_unix_ms(2026, 8, 20);
    store
        .conn
        .execute(
            "INSERT INTO expenses (id, category, amount_cents, description, voided, created_at, device_id)
             VALUES ('e4', 'Renta', 200000, 'RENTA AGOSTO', 0, ?1, 'pc')",
            rusqlite::params![t_ago20],
        )
        .unwrap();

    let summary = month_summary(&store.conn, 2026, 9).unwrap();

    assert_eq!(summary["totalCents"], 400_000); // $4000.00
    assert_eq!(summary["count"], 3);
    assert_eq!(summary["previousTotalCents"], 200_000); // $2000.00 mes pasado
    let change = summary["changePct"].as_f64().unwrap();
    assert!((change - 100.0).abs() < 0.01);
    assert_eq!(summary["biggestCategory"], "Renta");

    let by_cat = summary["byCategory"].as_array().unwrap();
    assert_eq!(by_cat.len(), 2);
    assert_eq!(by_cat[0]["category"], "Renta");
    assert_eq!(by_cat[0]["totalCents"], 350_000);
    let renta_share = by_cat[0]["sharePct"].as_f64().unwrap();
    assert!((renta_share - 87.5).abs() < 0.01);

    assert_eq!(by_cat[1]["category"], "Servicios");
    assert_eq!(by_cat[1]["totalCents"], 50_000);
}

#[test]
fn resumen_de_enero_compara_con_diciembre_y_el_de_diciembre_no_cuenta_enero() {
    let store = Store::open_memory("pc").unwrap();
    for (id, y, m, d, cents) in [
        ("d1", 2025, 12, 10, 30_000),
        ("e1", 2026, 1, 5, 60_000),
        ("e2", 2026, 1, 1, 10_000),
    ] {
        store
            .conn
            .execute(
                "INSERT INTO expenses (id, category, amount_cents, description, voided, created_at, device_id)
                 VALUES (?1, 'Renta', ?2, 'X', 0, ?3, 'pc')",
                rusqlite::params![id, cents, ymd_to_unix_ms(y, m, d)],
            )
            .unwrap();
    }

    let enero = month_summary(&store.conn, 2026, 1).unwrap();
    assert_eq!(enero["totalCents"], 70_000);
    assert_eq!(enero["previousTotalCents"], 30_000);

    let diciembre = month_summary(&store.conn, 2025, 12).unwrap();
    assert_eq!(diciembre["totalCents"], 30_000);
    assert_eq!(diciembre["count"], 1);
}
