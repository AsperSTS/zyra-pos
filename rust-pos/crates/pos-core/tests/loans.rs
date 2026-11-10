#![allow(deprecated)]
//! Préstamos: saldo, abonos, vencimiento, caja y convergencia entre equipos.

use pos_core::now_ms;
use pos_core::ops::{add_loan_payment, grant_loan, open_cash, upsert_customer, CustomerInput};
use pos_core::queries::{list_loans, loan_detail, loan_status, loan_totals};
use pos_core::store::Store;
use pos_core::Actor;

fn customer(actor: &Actor, store: &mut Store, name: &str) -> String {
    let value = upsert_customer(
        actor,
        store,
        CustomerInput {
            id: None,
            name: name.to_string(),
            phone: None,
            note: None,
            ..Default::default()
        },
    )
    .unwrap();
    value["id"].as_str().unwrap().to_string()
}

fn sync(from: &Store, to: &mut Store) {
    let events = from.export_since(None, 0, 100_000).unwrap();
    to.import(&events).unwrap();
}

#[test]
fn balance_goes_down_with_payments_until_settled() {
    let actor = Actor::system();
    let mut store = Store::open_memory("Caja").unwrap();
    let ana = customer(&actor, &mut store, "Ana");
    let loan = grant_loan(
        &actor,
        &mut store,
        &ana,
        50_000,
        None,
        "Para la renta",
        false,
    )
    .unwrap();
    let loan_id = loan["id"].as_str().unwrap().to_string();

    add_loan_payment(&actor, &mut store, &loan_id, 20_000, "efectivo", "", false).unwrap();
    let detail = loan_detail(&store.conn, &loan_id, now_ms())
        .unwrap()
        .unwrap();
    assert_eq!(detail["balance_cents"], 30_000);
    assert_eq!(detail["progress_pct"], 40);
    assert_eq!(detail["status"], "vigente");

    // No puede pasar del saldo.
    assert!(add_loan_payment(&actor, &mut store, &loan_id, 40_000, "efectivo", "", false).is_err());

    add_loan_payment(&actor, &mut store, &loan_id, 30_000, "efectivo", "", false).unwrap();
    let settled = loan_detail(&store.conn, &loan_id, now_ms())
        .unwrap()
        .unwrap();
    assert_eq!(settled["status"], "liquidado");
    assert_eq!(settled["payments"].as_array().unwrap().len(), 2);
    // Un préstamo liquidado ya no acepta abonos.
    assert!(add_loan_payment(&actor, &mut store, &loan_id, 1, "efectivo", "", false).is_err());
}

#[test]
fn overdue_only_when_due_date_passed_and_balance_left() {
    let actor = Actor::system();
    let now = now_ms();
    assert_eq!(loan_status(10_000, 0, Some(now - 1), now), "vencido");
    assert_eq!(
        loan_status(10_000, 0, Some(now + 86_400_000), now),
        "vigente"
    );
    assert_eq!(loan_status(10_000, 10_000, Some(now - 1), now), "liquidado");
    assert_eq!(loan_status(10_000, 0, None, now), "vigente");

    let mut store = Store::open_memory("Caja").unwrap();
    let ana = customer(&actor, &mut store, "Ana");
    grant_loan(
        &actor,
        &mut store,
        &ana,
        5_000,
        Some(now - 1_000),
        "",
        false,
    )
    .unwrap();
    let loans = list_loans(&store.conn, Some(&ana), now).unwrap();
    assert_eq!(loans[0]["status"], "vencido");
    let totals = loan_totals(&store.conn, now).unwrap();
    assert_eq!(totals["overdue"], 1);
    assert_eq!(totals["outstanding_cents"], 5_000);
}

#[test]
fn loan_from_cash_needs_an_open_drawer() {
    let actor = Actor::system();
    let mut store = Store::open_memory("Caja").unwrap();
    let ana = customer(&actor, &mut store, "Ana");
    assert!(grant_loan(&actor, &mut store, &ana, 5_000, None, "", true).is_err());

    open_cash(&actor, &mut store, 100_000, "").unwrap();
    grant_loan(&actor, &mut store, &ana, 5_000, None, "", true).unwrap();
    let moves: i64 = store
        .conn
        .query_row(
            "SELECT COUNT(*) FROM cash_moves WHERE kind = 'out' AND reason LIKE 'Préstamo%'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(moves, 1);
}

#[test]
fn two_devices_converge_on_the_same_loans() {
    let actor = Actor::system();
    let mut mac = Store::open_memory("Mac").unwrap();
    let mut phone = Store::open_memory("iPhone").unwrap();
    let ana = customer(&actor, &mut mac, "Ana");
    sync(&mac, &mut phone);

    let loan = grant_loan(&actor, &mut mac, &ana, 80_000, None, "", false).unwrap();
    let loan_id = loan["id"].as_str().unwrap().to_string();
    sync(&mac, &mut phone);
    add_loan_payment(
        &actor,
        &mut phone,
        &loan_id,
        25_000,
        "transferencia",
        "",
        false,
    )
    .unwrap();
    sync(&phone, &mut mac);

    let now = now_ms();
    let on_mac = list_loans(&mac.conn, None, now).unwrap();
    let on_phone = list_loans(&phone.conn, None, now).unwrap();
    assert_eq!(on_mac, on_phone);
    assert_eq!(on_mac[0]["balance_cents"], 55_000);
    assert_eq!(mac.state_hash().unwrap(), phone.state_hash().unwrap());
}

#[test]
fn los_abonos_invalidos_explican_el_motivo_en_espanol() {
    let actor = Actor::system();
    let mut store = Store::open_memory("Caja").unwrap();
    let ana = customer(&actor, &mut store, "Ana");
    let loan = grant_loan(&actor, &mut store, &ana, 10_000, None, "", false).unwrap();
    let id = loan["id"].as_str().unwrap().to_string();
    let error = |store: &mut Store, id: &str, cents: i64| {
        add_loan_payment(&actor, store, id, cents, "efectivo", "", false)
            .unwrap_err()
            .to_string()
    };

    assert!(error(&mut store, &id, 0).contains("mayor que cero"));
    assert!(error(&mut store, "no-existe", 100).contains("no existe"));
    assert!(error(&mut store, &id, 10_001).contains("mayor al saldo pendiente (10000)"));
    add_loan_payment(&actor, &mut store, &id, 10_000, "efectivo", "", false).unwrap();
    assert!(error(&mut store, &id, 1).contains("ya está liquidado"));
}

#[test]
fn un_prestamo_invalido_explica_el_motivo_en_espanol() {
    let actor = Actor::system();
    let mut store = Store::open_memory("Caja").unwrap();
    let ana = customer(&actor, &mut store, "Ana");
    let mut error = |cliente: &str, centavos: i64, de_caja: bool| {
        grant_loan(&actor, &mut store, cliente, centavos, None, "", de_caja)
            .unwrap_err()
            .to_string()
    };
    assert!(error(&ana, 0, false).contains("mayor que cero"));
    assert!(error("no-existe", 100, false).contains("El cliente no existe"));
    assert!(error(&ana, 100, true).contains("No hay caja abierta"));
}
