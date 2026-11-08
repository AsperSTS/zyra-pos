//! Lo que tiene que ser verdad antes de construir cualquier pantalla:
//! dos dispositivos que nunca se vieron terminan con el mismo estado.

use pos_core::ops::{
    cancel_sale, create_sale, upsert_product, BarcodeInput, ProductInput, SaleInput, SaleItemInput,
};
use pos_core::store::Store;
use pos_core::Actor;

fn actor() -> Actor {
    Actor::system()
}

fn product(store: &mut Store, name: &str, barcode: &str, price: i64, stock: i64) -> String {
    let act = actor();
    let value = upsert_product(
        &act,
        store,
        ProductInput {
            id: None,
            barcode: Some(barcode.to_string()),
            internal_code: None,
            name: name.to_string(),
            category: Some("Prueba".to_string()),
            price_cents: price,
            cost_cents: Some(price / 2),
            unit: Some("PIEZA".to_string()),
            stock_min_milli: Some(1000),
            active: Some(true),
            barcodes: Some(Vec::<BarcodeInput>::new()),
            initial_stock_milli: Some(stock * 1000),
            ..Default::default()
        },
    )
    .unwrap();
    value["id"].as_str().unwrap().to_string()
}

fn sell(store: &mut Store, product_id: &str, qty: i64, method: &str, paid: i64) -> String {
    let act = actor();
    let price: i64 = store
        .conn
        .query_row(
            "SELECT price_cents FROM products WHERE id = ?1",
            rusqlite::params![product_id],
            |r| r.get(0),
        )
        .unwrap_or(1000);
    let total = qty * price;
    let paid = if method == "efectivo" {
        paid.max(total)
    } else {
        paid
    };
    let value = create_sale(
        &act,
        store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(product_id.to_string()),
                code: None,
                name: None,
                qty_milli: qty * 1000,
                unit_price_cents: price,
                discount_cents: None,
                price_override_reason: None,
            }],
            payment_method: method.to_string(),
            paid_cents: paid,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        },
    )
    .unwrap();
    value["id"].as_str().unwrap().to_string()
}

fn stock(store: &Store, product_id: &str) -> i64 {
    store
        .conn
        .query_row(
            "SELECT COALESCE(SUM(delta_milli), 0) FROM stock_moves WHERE product_id = ?1",
            [product_id],
            |row| row.get(0),
        )
        .unwrap()
}

fn exchange(a: &mut Store, b: &mut Store) {
    let from_a = a.export_since(None, 0, 100_000).unwrap();
    let from_b = b.export_since(None, 0, 100_000).unwrap();
    b.import(&from_a).unwrap();
    a.import(&from_b).unwrap();
}

fn sales_count(store: &Store) -> i64 {
    store
        .conn
        .query_row("SELECT COUNT(*) FROM sales", [], |row| row.get(0))
        .unwrap()
}

#[test]
fn dos_dispositivos_convergen_sin_red() {
    let mut a = Store::open_memory("Caja A").unwrap();
    let mut b = Store::open_memory("Caja B").unwrap();

    let product_id = product(&mut a, "SABRITAS", "7501000000001", 1800, 10);
    exchange(&mut a, &mut b);

    sell(&mut a, &product_id, 2, "efectivo", 5000);
    sell(&mut b, &product_id, 3, "tarjeta", 0);

    assert_eq!(stock(&a, &product_id), 8000);
    assert_eq!(stock(&b, &product_id), 7000);

    exchange(&mut a, &mut b);

    assert_eq!(a.state_hash().unwrap(), b.state_hash().unwrap());
    assert_eq!(stock(&a, &product_id), 5000);
    assert_eq!(stock(&b, &product_id), 5000);
    assert_eq!(sales_count(&a), 2);
    assert_eq!(sales_count(&b), 2);
}

#[test]
fn importar_dos_veces_no_duplica() {
    let mut a = Store::open_memory("Caja A").unwrap();
    let mut b = Store::open_memory("Caja B").unwrap();

    let product_id = product(&mut a, "COCA", "7501000000002", 2200, 8);
    exchange(&mut a, &mut b);
    sell(&mut a, &product_id, 1, "efectivo", 2200);

    let events = a.export_since(None, 0, 10_000).unwrap();
    let first = b.import(&events).unwrap();
    let before = b.state_hash().unwrap();
    let second = b.import(&events).unwrap();
    let after = b.state_hash().unwrap();

    assert!(first > 0);
    assert_eq!(second, 0);
    assert_eq!(before, after);
    assert_eq!(sales_count(&b), 1);
}

#[test]
fn desorden_de_entrega_no_cambia_el_resultado() {
    let mut a = Store::open_memory("Caja A").unwrap();
    let mut b = Store::open_memory("Caja B").unwrap();

    let product_id = product(&mut a, "AGUA", "7501000000003", 1500, 12);
    sell(&mut a, &product_id, 1, "efectivo", 1500);
    sell(&mut a, &product_id, 2, "tarjeta", 0);

    let mut events = a.export_since(None, 0, 10_000).unwrap();
    events.reverse();
    b.import(&events).unwrap();

    assert_eq!(a.state_hash().unwrap(), b.state_hash().unwrap());
    assert_eq!(stock(&b, &product_id), 9000);
}

#[test]
fn vender_la_ultima_pieza_en_dos_equipos_es_sobregiro_no_perdida() {
    let mut a = Store::open_memory("Caja A").unwrap();
    let mut b = Store::open_memory("Caja B").unwrap();

    let product_id = product(&mut a, "PELUCHE", "7501000000004", 12000, 1);
    exchange(&mut a, &mut b);

    sell(&mut a, &product_id, 1, "efectivo", 12000);
    sell(&mut b, &product_id, 1, "efectivo", 12000);

    exchange(&mut a, &mut b);

    assert_eq!(sales_count(&a), 2);
    assert_eq!(sales_count(&b), 2);
    assert_eq!(stock(&a, &product_id), -1000);
    assert_eq!(stock(&b, &product_id), -1000);
    assert_eq!(a.state_hash().unwrap(), b.state_hash().unwrap());
}

#[test]
fn el_ultimo_precio_gana_y_ambos_quedan_iguales() {
    let mut a = Store::open_memory("Caja A").unwrap();
    let mut b = Store::open_memory("Caja B").unwrap();

    let product_id = product(&mut a, "CHOCOLATE", "7501000000005", 1200, 5);
    exchange(&mut a, &mut b);

    let act = actor();
    // A cambia el precio y luego B lo cambia después: gana B.
    upsert_product(
        &act,
        &mut a,
        ProductInput {
            id: Some(product_id.clone()),
            barcode: Some("7501000000005".to_string()),
            internal_code: None,
            name: "CHOCOLATE".to_string(),
            category: Some("Prueba".to_string()),
            price_cents: 1500,
            cost_cents: Some(600),
            unit: Some("PIEZA".to_string()),
            stock_min_milli: Some(1000),
            active: Some(true),
            barcodes: None,
            initial_stock_milli: None,
            ..Default::default()
        },
    )
    .unwrap();

    std::thread::sleep(std::time::Duration::from_millis(3));

    upsert_product(
        &act,
        &mut b,
        ProductInput {
            id: Some(product_id.clone()),
            barcode: Some("7501000000005".to_string()),
            internal_code: None,
            name: "CHOCOLATE".to_string(),
            category: Some("Prueba".to_string()),
            price_cents: 1800,
            cost_cents: Some(600),
            unit: Some("PIEZA".to_string()),
            stock_min_milli: Some(1000),
            active: Some(true),
            barcodes: None,
            initial_stock_milli: None,
            ..Default::default()
        },
    )
    .unwrap();

    exchange(&mut a, &mut b);

    let price_a: i64 = a
        .conn
        .query_row(
            "SELECT price_cents FROM products WHERE id = ?1",
            [&product_id],
            |row| row.get(0),
        )
        .unwrap();
    let price_b: i64 = b
        .conn
        .query_row(
            "SELECT price_cents FROM products WHERE id = ?1",
            [&product_id],
            |row| row.get(0),
        )
        .unwrap();

    assert_eq!(price_a, 1800);
    assert_eq!(price_b, 1800);
    assert_eq!(a.state_hash().unwrap(), b.state_hash().unwrap());
}

#[test]
fn cancelar_devuelve_el_stock_y_se_sincroniza() {
    let mut a = Store::open_memory("Caja A").unwrap();
    let mut b = Store::open_memory("Caja B").unwrap();

    let product_id = product(&mut a, "LAPIZ", "7501000000006", 800, 10);
    exchange(&mut a, &mut b);
    let sale_id = sell(&mut a, &product_id, 4, "efectivo", 3200);

    assert_eq!(stock(&a, &product_id), 6000);
    let act = actor();
    cancel_sale(&act, &mut a, &sale_id, "prueba").unwrap();
    assert_eq!(stock(&a, &product_id), 10000);

    exchange(&mut a, &mut b);
    assert_eq!(stock(&b, &product_id), 10000);
    assert_eq!(a.state_hash().unwrap(), b.state_hash().unwrap());
}

#[test]
fn reconstruir_desde_el_log_da_el_mismo_estado() {
    let mut a = Store::open_memory("Caja A").unwrap();
    let product_id = product(&mut a, "GOMA", "7501000000007", 600, 10);
    sell(&mut a, &product_id, 3, "efectivo", 1800);

    let before = a.state_hash().unwrap();
    a.rebuild().unwrap();
    let after = a.state_hash().unwrap();

    assert_eq!(before, after);
    assert_eq!(stock(&a, &product_id), 7000);
}

#[test]
fn los_folios_no_chocan_entre_dispositivos() {
    let mut a = Store::open_memory("Caja A").unwrap();
    let mut b = Store::open_memory("Caja B").unwrap();

    let product_id = product(&mut a, "REGLA", "7501000000008", 700, 10);
    exchange(&mut a, &mut b);

    let sale_a = a
        .conn
        .query_row("SELECT folio FROM sales ORDER BY created_at", [], |row| {
            row.get::<_, String>(0)
        })
        .ok();
    sell(&mut a, &product_id, 1, "efectivo", 700);
    sell(&mut b, &product_id, 1, "efectivo", 700);
    exchange(&mut a, &mut b);

    let folios: Vec<String> = {
        let mut stmt = a
            .conn
            .prepare("SELECT folio FROM sales ORDER BY folio")
            .unwrap();
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        rows
    };
    assert_eq!(folios.len(), 2);
    assert_ne!(folios[0], folios[1]);
    assert!(sale_a.is_none());
}
