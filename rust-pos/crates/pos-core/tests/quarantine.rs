//! Pruebas de revocación de equipos y resolución de cuarentena (R62).

use std::sync::Arc;

use rusqlite::params;

use pos_core::auth::{Actor, Role};
use pos_core::clock::FixedClock;
use pos_core::ops::{self, ProductInput, SaleInput, SaleItemInput};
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

// R62
#[test]
fn un_telefono_revocado_que_vende_sin_red_no_mete_sus_ventas_al_log_hasta_que_el_dueno_las_acepta()
{
    let clock = Arc::new(FixedClock::new(1_700_000_000_000));
    let mut pc = Store::open_memory_with_clock("PC Central", clock.clone()).unwrap();
    let mut phone = Store::open_memory_with_clock("iPhone", clock.clone()).unwrap();

    let owner = owner_actor();
    let cashier = cashier_actor();

    // 1. Alta de producto en PC y sincronización inicial al teléfono
    let val = ops::upsert_product(&owner, &mut pc, sample_product("Cuaderno", "75010001")).unwrap();
    let prod_id = val["id"].as_str().unwrap().to_string();

    let catalog_events = pc.export_since(None, 0, 100).unwrap();
    phone.import_applied(&catalog_events).unwrap();

    // 2. El dueño revoca el teléfono en la PC
    let phone_device_id = phone.device_id.clone();
    let rev_event =
        ops::revoke_device(&owner, &mut pc, &phone_device_id, "Equipo extraviado").unwrap();
    assert_eq!(rev_event.kind, "device.revoked");

    // 3. El teléfono, aislado sin red, realiza una venta localmente
    let sale_input = SaleInput {
        items: vec![SaleItemInput {
            product_id: Some(prod_id),
            code: None,
            name: None,
            qty_milli: 1000,
            unit_price_cents: 3500,
            discount_cents: None,

            price_override_reason: None,
        }],
        payment_method: ops::PAYMENT_CASH.to_string(),
        paid_cents: 4000,
        payments: None,
        customer_id: None,
        discount_cents: 0,
        note: "venta offline en teléfono".to_string(),
    };
    let sale_val = ops::create_sale(&cashier, &mut phone, sale_input).unwrap();
    let sale_id = sale_val["id"].as_str().unwrap().to_string();

    // 4. Se intentan importar los eventos del teléfono a la PC
    let phone_events = phone.export_since(Some(&phone_device_id), 0, 100).unwrap();
    let report = pc.import_report(&phone_events).unwrap();

    // R62: No se aplican al log principal, se van a cuarentena
    assert_eq!(report.quarantined, 1);
    assert_eq!(report.applied, 0);

    let pc_sales_count: i64 = pc
        .conn
        .query_row("SELECT COUNT(*) FROM sales", [], |r| r.get(0))
        .unwrap();
    assert_eq!(pc_sales_count, 0);

    let sale_event = &phone_events[0];
    let q_count: i64 = pc
        .conn
        .query_row(
            "SELECT COUNT(*) FROM quarantine WHERE quarantine_id = ?1 AND status = 'quarantined'",
            params![&sale_event.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(q_count, 1);

    // 5. El dueño revisa y acepta la venta en cuarentena
    let accepted =
        ops::resolve_quarantine(&owner, &mut pc, &sale_event.id, true, "Venta válida").unwrap();
    assert!(accepted.is_some());

    let pc_sales_after: i64 = pc
        .conn
        .query_row(
            "SELECT COUNT(*) FROM sales WHERE id = ?1",
            [&sale_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(pc_sales_after, 1);

    // 6. El teléfono se entera de la revocación y deja de vender
    phone.import_applied(&[rev_event]).unwrap();

    let fail_sale = SaleInput {
        items: vec![SaleItemInput {
            product_id: None,
            code: None,
            name: Some("Dulce".to_string()),
            qty_milli: 1000,
            unit_price_cents: 100,
            discount_cents: None,

            price_override_reason: None,
        }],
        payment_method: ops::PAYMENT_CASH.to_string(),
        paid_cents: 100,
        payments: None,
        customer_id: None,
        discount_cents: 0,
        note: "".to_string(),
    };
    let err = ops::create_sale(&cashier, &mut phone, fail_sale).unwrap_err();
    assert!(err.to_string().contains("Este equipo fue dado de baja"));
}

// R62
#[test]
fn descartar_evento_en_cuarentena_no_aplica_al_log_y_solo_dueno_resuelve() {
    let clock = Arc::new(FixedClock::new(1_700_000_000_000));
    let mut pc = Store::open_memory_with_clock("PC", clock.clone()).unwrap();
    let mut phone = Store::open_memory_with_clock("iPhone", clock).unwrap();

    let owner = owner_actor();
    let cashier = cashier_actor();

    ops::revoke_device(&owner, &mut pc, &phone.device_id, "Baja temporal").unwrap();

    // Cajero intenta revocar otro equipo y es rechazado
    let cashier_err = ops::revoke_device(&cashier, &mut pc, "dev-x", "motivo").unwrap_err();
    assert!(cashier_err.to_string().contains("Solo el dueño"));

    // Evento de stock en teléfono revocado
    let val = ops::upsert_product(&owner, &mut phone, sample_product("Goma", "75010099")).unwrap();
    let prod_id = val["id"].as_str().unwrap();
    ops::add_stock(&owner, &mut phone, prod_id, 2000, "ajuste", "").unwrap();
    let events = phone
        .export_since(Some(&phone.device_id.clone()), 0, 100)
        .unwrap();
    let ev = events.last().unwrap();
    let ev_id = ev.id.clone();

    let report = pc.import_report(std::slice::from_ref(ev)).unwrap();
    assert_eq!(report.quarantined, 1);

    // Cajero intenta resolver cuarentena y es rechazado
    let cashier_res_err =
        ops::resolve_quarantine(&cashier, &mut pc, &ev_id, false, "rechazar").unwrap_err();
    assert!(cashier_res_err.to_string().contains("Solo el dueño"));

    // Dueño descarta la operación
    let res =
        ops::resolve_quarantine(&owner, &mut pc, &ev_id, false, "Operación fraudulenta").unwrap();
    assert!(res.is_none());

    let status: String = pc
        .conn
        .query_row(
            "SELECT status FROM quarantine WHERE quarantine_id = ?1",
            [&ev_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(status, "rejected");
}

fn admin_actor() -> Actor {
    let now = pos_core::now_ms();
    Actor::new("usr-admin", "Encargado", Role::Admin, now).with_step_up(now)
}

// TS.3 / B28 / R62: Cuarentena determinista, sobrevive rebuild(), permisos exclusivos del dueño y convergencia
#[test]
fn cuarentena_sobrevive_rebuild_rechaza_encargado_y_dueno_resuelve_con_convergencia() {
    let clock = Arc::new(FixedClock::new(1_700_000_000_000));
    let mut tienda_a = Store::open_memory_with_clock("Tienda-A", clock.clone()).unwrap();
    let mut tienda_b = Store::open_memory_with_clock("Tienda-B", clock.clone()).unwrap();
    let mut phone = Store::open_memory_with_clock("iPhone-Off", clock.clone()).unwrap();

    let owner = owner_actor();
    let admin = admin_actor();

    // 1. Catálogo inicial sincronizado
    let prod =
        ops::upsert_product(&owner, &mut tienda_a, sample_product("Lapiz", "75099901")).unwrap();
    let prod_id = prod["id"].as_str().unwrap().to_string();
    let cat_events = tienda_a.export_since(None, 0, 100).unwrap();
    tienda_b.import_applied(&cat_events).unwrap();
    phone.import_applied(&cat_events).unwrap();

    // 2. El dueño revoca el teléfono en Tienda A
    let phone_dev = phone.device_id.clone();
    let rev_ev = ops::revoke_device(&owner, &mut tienda_a, &phone_dev, "Extraviado").unwrap();
    tienda_b.import_applied(&[rev_ev]).unwrap();

    // 3. Teléfono genera venta aislada
    let sale_input = SaleInput {
        items: vec![SaleItemInput {
            product_id: Some(prod_id),
            code: None,
            name: None,
            qty_milli: 1000,
            unit_price_cents: 3500,
            discount_cents: None,

            price_override_reason: None,
        }],
        payment_method: ops::PAYMENT_CASH.to_string(),
        paid_cents: 3500,
        payments: None,
        customer_id: None,
        discount_cents: 0,
        note: "venta offline".to_string(),
    };
    ops::create_sale(&cashier_actor(), &mut phone, sale_input).unwrap();
    let phone_events = phone.export_since(Some(&phone_dev), 0, 100).unwrap();
    assert_eq!(phone_events.len(), 1);
    let q_event = phone_events[0].clone();

    // 4. Se importa en Tienda A y Tienda B: va a cuarentena
    let rep_a = tienda_a
        .import_report(std::slice::from_ref(&q_event))
        .unwrap();
    assert_eq!(rep_a.quarantined, 1);
    let rep_b = tienda_b
        .import_report(std::slice::from_ref(&q_event))
        .unwrap();
    assert_eq!(rep_b.quarantined, 1);

    // 5. rebuild() en Tienda A: la fila sigue en cuarentena con su event_json íntegro
    tienda_a.rebuild().unwrap();
    let q_rows =
        pos_core::queries::devices::list_quarantine(&tienda_a.conn, Some("quarantined")).unwrap();
    assert_eq!(q_rows.len(), 1);
    assert_eq!(q_rows[0].quarantine_id, q_event.id);
    assert!(!q_rows[0].event_json.is_empty());

    // 6. Un encargado (Admin) intenta resolverla y recibe error de permiso (R62: solo el dueño)
    let admin_err = ops::resolve_quarantine(
        &admin,
        &mut tienda_a,
        &q_event.id,
        true,
        "aprobada por encargado",
    )
    .unwrap_err();
    assert!(admin_err.to_string().contains("Solo el dueño"));

    // 7. Dueño sin step-up reciente es rechazado (R60)
    let owner_no_stepup = Actor::new("usr-owner", "Dueño", Role::Owner, 1_700_000_000_000);
    let stepup_err = ops::resolve_quarantine(
        &owner_no_stepup,
        &mut tienda_a,
        &q_event.id,
        true,
        "aprobada",
    )
    .unwrap_err();
    assert!(matches!(
        stepup_err,
        pos_core::error::CoreError::StepUpRequired
    ));

    // 8. Dueño con step-up aprueba la venta
    let accepted = ops::resolve_quarantine(
        &owner,
        &mut tienda_a,
        &q_event.id,
        true,
        "Venta válida autorizada",
    )
    .unwrap();
    assert!(accepted.is_some());

    // 9. Sincronizar Tienda A -> Tienda B: Tienda B recibe la resolución y aplica el evento
    let sync_events = tienda_a
        .export_since(Some(&tienda_a.device_id.clone()), 0, 100)
        .unwrap();
    tienda_b.import_applied(&sync_events).unwrap();

    // 10. Ambas tiendas tienen la venta y la resolución registrada
    let sales_a: i64 = tienda_a
        .conn
        .query_row("SELECT COUNT(*) FROM sales", [], |r| r.get(0))
        .unwrap();
    let sales_b: i64 = tienda_b
        .conn
        .query_row("SELECT COUNT(*) FROM sales", [], |r| r.get(0))
        .unwrap();
    assert_eq!(sales_a, 1);
    assert_eq!(sales_b, 1);

    // Ambos state_hash convergen
    assert_eq!(
        tienda_a.state_hash().unwrap(),
        tienda_b.state_hash().unwrap()
    );
}
