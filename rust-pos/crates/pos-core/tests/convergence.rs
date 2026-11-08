#![allow(deprecated)]
//! Prueba de caos: convergencia por propiedades (T1.10, R1–R75).
//!
//! Genera múltiples dispositivos independientes ejecutando operaciones aleatorias
//! y verifica que al intercambiar todos los eventos en lotes arbitrarios, con
//! desorden y duplicados, todos los dispositivos convergen exactamente en el
//! mismo `state_hash()`, y que `rebuild()` e importación repetida no lo alteran.

use std::collections::HashMap;
use std::sync::Arc;

use pos_core::clock::SystemClock;
use pos_core::events::payloads::SaleRefundLinePayload;
use pos_core::events::NewEvent;
use pos_core::model::Event;
use pos_core::ops::{
    add_cash_move, add_loan_payment, cancel_pending_price, cancel_sale, close_cash, create_sale,
    delete_expense, grant_loan, open_cash, receive_stock, record_expense, resolve_code_conflict,
    update_setting, upsert_customer, upsert_product, CustomerInput, ExpenseInput, ProductInput,
    ReceiveStockInput, SaleInput, SaleItemInput,
};
use pos_core::store::Store;
use pos_core::{Actor, Cents, Milli};
use proptest::prelude::*;
use rand::seq::{IndexedRandom, SliceRandom};
use rand::SeedableRng;
use serde_json::json;

#[derive(Clone, Debug)]
enum Op {
    CreateProduct(u8, i64, i64),
    UpdatePrice(u8, i64),
    ReceiveStockScheduled(u8, i64, i64),
    CancelPendingPrice(u8),
    OpenCash(i64),
    CloseCash(Option<i64>),
    CashMove(bool, i64),
    RecordAndVoidExpense(u8, i64, bool),
    SaleMixed(u8, i64, i64),
    CancelSale(usize),
    RefundSale(usize),
    CustomerAndLoan(u8, i64, i64),
    BarcodeCollision(u8, u8, i64),
    ResolveConflict(u8),
    UpdateSetting(u8, u8),
}

fn op_strategy() -> impl Strategy<Value = Op> {
    prop_oneof![
        (0u8..6, 100i64..5_000, 1_000i64..20_000).prop_map(|(c, p, s)| Op::CreateProduct(c, p, s)),
        (0u8..6, 100i64..5_000).prop_map(|(c, p)| Op::UpdatePrice(c, p)),
        (0u8..6, 1_000i64..5_000, 200i64..6_000)
            .prop_map(|(c, q, np)| Op::ReceiveStockScheduled(c, q, np)),
        (0u8..6).prop_map(Op::CancelPendingPrice),
        (500i64..10_000).prop_map(Op::OpenCash),
        any::<Option<i64>>().prop_map(Op::CloseCash),
        (any::<bool>(), 50i64..2_000).prop_map(|(i, a)| Op::CashMove(i, a)),
        (0u8..4, 100i64..3_000, any::<bool>())
            .prop_map(|(k, a, v)| Op::RecordAndVoidExpense(k, a, v)),
        (0u8..6, 1i64..3, 0i64..3_000).prop_map(|(c, q, p)| Op::SaleMixed(c, q, p)),
        any::<usize>().prop_map(Op::CancelSale),
        any::<usize>().prop_map(Op::RefundSale),
        (0u8..4, 500i64..10_000, 100i64..5_000).prop_map(|(c, a, p)| Op::CustomerAndLoan(c, a, p)),
        (0u8..6, 1u8..4, 200i64..4_000).prop_map(|(c, s, p)| Op::BarcodeCollision(c, s, p)),
        (0u8..6).prop_map(Op::ResolveConflict),
        (0u8..3, 0u8..4).prop_map(|(k, v)| Op::UpdateSetting(k, v)),
    ]
}

struct DevTracker {
    actor: Actor,
    created_products: HashMap<u8, String>,
    created_sales: Vec<(String, Option<String>, i64)>,
    created_loans: Vec<String>,
    is_cash_open: bool,
}

impl DevTracker {
    fn new() -> Self {
        Self {
            actor: Actor::system(),
            created_products: HashMap::new(),
            created_sales: Vec::new(),
            created_loans: Vec::new(),
            is_cash_open: false,
        }
    }
}

fn test_prod(id: Option<String>, c: u8, name: String, p: i64, s: i64) -> ProductInput {
    ProductInput {
        id,
        barcode: Some(format!("7501000000{:02}", c)),
        internal_code: None,
        name,
        category: Some("General".into()),
        price_cents: p,
        cost_cents: Some(p / 2),
        unit: Some("PIEZA".into()),
        stock_min_milli: Some(1000),
        active: Some(true),
        barcodes: None,
        initial_stock_milli: if s > 0 { Some(s) } else { None },
        ..Default::default()
    }
}

fn exec_catalog_op(tracker: &mut DevTracker, store: &mut Store, op: &Op) {
    match op {
        Op::CreateProduct(c, p, s) => {
            let inp = test_prod(None, *c, format!("PRODUCTO {}", c), *p, *s);
            if let Ok(val) = upsert_product(&tracker.actor, store, inp) {
                if let Some(id) = val["id"].as_str() {
                    tracker.created_products.insert(*c, id.to_string());
                }
            }
        }
        Op::UpdatePrice(c, p) => {
            if let Some(prod_id) = tracker.created_products.get(c).cloned() {
                let inp = test_prod(Some(prod_id), *c, format!("PRODUCTO {} MOD", c), *p, 0);
                let _ = upsert_product(&tracker.actor, store, inp);
            }
        }
        Op::BarcodeCollision(c, s, p) => {
            let inp = test_prod(None, *c, format!("COLLISION {} S{}", c, s), *p, 1000);
            let _ = upsert_product(&tracker.actor, store, inp);
        }
        Op::ReceiveStockScheduled(c, qty, new_price) => {
            if let Some(prod_id) = tracker.created_products.get(c).cloned() {
                let _ = receive_stock(
                    &tracker.actor,
                    store,
                    ReceiveStockInput {
                        product_id: prod_id,
                        qty_milli: *qty,
                        unit_cost_cents: Some(*new_price / 2),
                        price_strategy: Some("NEW_ONLY".into()),
                        new_price_cents: Some(*new_price),
                        supplier: None,
                        reference: None,
                        note: Some("Entrada programada caos".into()),
                        reason: Some("compra".into()),
                    },
                );
            }
        }
        Op::CancelPendingPrice(c) => {
            if let Some(prod_id) = tracker.created_products.get(c).cloned() {
                let _ = cancel_pending_price(&tracker.actor, store, &prod_id);
            }
        }
        Op::ResolveConflict(c) => {
            if let Some(prod_id) = tracker.created_products.get(c).cloned() {
                let code = format!("7501000000{:02}", c);
                let _ = resolve_code_conflict(&tracker.actor, store, &code, &prod_id);
            }
        }
        Op::UpdateSetting(k, v) => {
            let key = match k % 3 {
                0 => "business_name",
                1 => "receipt_footer",
                _ => "currency_symbol",
            };
            let val = format!("VAL_{}", v);
            let _ = update_setting(&tracker.actor, store, key, &val);
        }
        _ => {}
    }
}

fn exec_cash_op(tracker: &mut DevTracker, store: &mut Store, op: &Op) {
    match op {
        Op::OpenCash(opening)
            if !tracker.is_cash_open
                && open_cash(&tracker.actor, store, *opening, "Apertura").is_ok() =>
        {
            tracker.is_cash_open = true;
        }
        Op::CloseCash(counted)
            if tracker.is_cash_open
                && close_cash(&tracker.actor, store, counted.map(Cents), "Cierre").is_ok() =>
        {
            tracker.is_cash_open = false;
        }
        Op::CashMove(is_in, amt) if tracker.is_cash_open => {
            let kind = if *is_in { "in" } else { "out" };
            let _ = add_cash_move(&tracker.actor, store, kind, *amt, "Movimiento de prueba");
        }
        Op::RecordAndVoidExpense(k, amt, should_void) => {
            if let Ok(res) = record_expense(
                &tracker.actor,
                store,
                ExpenseInput {
                    description: format!("GASTO CAOS {}", k),
                    amount_cents: *amt,
                    category: Some("Servicios".into()),
                    recipient: None,
                },
            ) {
                if *should_void {
                    if let Some(exp_id) = res["id"].as_str() {
                        let _ = delete_expense(
                            &tracker.actor,
                            store,
                            exp_id,
                            Some("Anulado caos".into()),
                        );
                    }
                }
            }
        }
        _ => {}
    }
}

fn exec_sale_op(tracker: &mut DevTracker, store: &mut Store, op: &Op) {
    match op {
        Op::SaleMixed(c, qty, cash) => {
            let prod_id = tracker.created_products.get(c).cloned();
            let total = *qty * 1000;
            let method = if *cash >= total { "efectivo" } else { "mixto" };
            let input = SaleInput {
                items: vec![SaleItemInput {
                    product_id: prod_id.clone(),
                    code: Some(format!("7501000000{:02}", c)),
                    name: Some(format!("ARTICULO {}", c)),
                    qty_milli: *qty * 1000,
                    unit_price_cents: 1000,
                    discount_cents: None,

                    price_override_reason: None,
                }],
                payment_method: method.into(),
                paid_cents: total,
                payments: None,
                customer_id: None,
                discount_cents: 0,
                note: "Venta caos".into(),
            };
            if let Ok(res) = create_sale(&tracker.actor, store, input) {
                if let Some(id) = res["id"].as_str() {
                    tracker.created_sales.push((id.to_string(), prod_id, total));
                }
            }
        }
        Op::CancelSale(sale_pick) if !tracker.created_sales.is_empty() => {
            let idx = sale_pick % tracker.created_sales.len();
            let (ref sale_id, _, _) = tracker.created_sales[idx];
            let _ = cancel_sale(&tracker.actor, store, sale_id, "Cancelación caos");
        }
        Op::RefundSale(sale_pick) if !tracker.created_sales.is_empty() => {
            let idx = sale_pick % tracker.created_sales.len();
            let (ref sale_id, ref prod_id, total) = tracker.created_sales[idx];
            let refund_id = uuid::Uuid::now_v7().to_string();
            let _ = store.emit_batch(
                Some(&tracker.actor.user_id),
                vec![NewEvent {
                    kind: "sale.refunded".into(),
                    payload: json!({
                        "refund_id": refund_id,
                        "sale_id": sale_id,
                        "amount_cents": total,
                        "method": "efectivo",
                        "note": "Devolución caos",
                        "lines": [SaleRefundLinePayload {
                            sale_item_id: None,
                            product_id: prod_id.clone(),
                            qty_milli: Milli(1000),
                            amount_cents: Cents(total),
                            restocked: true,
                        }],
                    }),
                }],
            );
        }
        _ => {}
    }
}

fn exec_loan_op(tracker: &mut DevTracker, store: &mut Store, op: &Op) {
    if let Op::CustomerAndLoan(c, amt, abono) = op {
        let cust = CustomerInput {
            id: None,
            name: format!("CLIENTE CAOS {}", c),
            phone: Some("5512345678".into()),
            note: None,
            ..Default::default()
        };
        if let Ok(val) = upsert_customer(&tracker.actor, store, cust) {
            if let Some(cust_id) = val["id"].as_str() {
                if let Ok(l_val) = grant_loan(
                    &tracker.actor,
                    store,
                    cust_id,
                    *amt,
                    None,
                    "Préstamo caos",
                    false,
                ) {
                    if let Some(lid) = l_val["id"].as_str() {
                        tracker.created_loans.push(lid.to_string());
                        let _ = add_loan_payment(
                            &tracker.actor,
                            store,
                            lid,
                            *abono,
                            "transferencia",
                            "Abono caos",
                            false,
                        );
                    }
                }
            }
        }
    }
}

fn distribute_events_with_chaos(stores: &mut [Store], all_events: &[Event], seed: u64) {
    let mut rng = rand::rngs::StdRng::seed_from_u64(seed);

    for (i, store) in stores.iter_mut().enumerate() {
        let mut dev_events = all_events.to_vec();
        // Insertar duplicados deliberados (R1, R18)
        let dup_count = (dev_events.len() / 4).max(1);
        for _ in 0..dup_count {
            if let Some(ev) = all_events.choose(&mut rng) {
                dev_events.push(ev.clone());
            }
        }
        // Mezclar aleatoriamente el orden de entrega (B18)
        dev_events.shuffle(&mut rng);

        // Particionar en lotes aleatorios
        let mut idx = 0;
        let mut chunk_size_seed = i + 1;
        while idx < dev_events.len() {
            let chunk_len = ((chunk_size_seed * 7) % 5 + 1).min(dev_events.len() - idx);
            let chunk = &dev_events[idx..idx + chunk_len];
            store.import(chunk).unwrap();
            idx += chunk_len;
            chunk_size_seed += 3;
        }
    }
}

fn run_convergence_simulation(device_ops: Vec<Vec<Op>>, chaos_seed: u64) {
    let num_devices = device_ops.len();
    assert!((2..=4).contains(&num_devices));

    let mut stores = Vec::new();
    let mut trackers = Vec::new();

    for d in 0..num_devices {
        let store =
            Store::open_memory_with_clock(&format!("Caja {}", d), Arc::new(SystemClock)).unwrap();
        stores.push(store);
        trackers.push(DevTracker::new());
    }

    // 1. Ejecutar operaciones en cada equipo de forma independiente
    for d in 0..num_devices {
        for op in &device_ops[d] {
            exec_catalog_op(&mut trackers[d], &mut stores[d], op);
            exec_cash_op(&mut trackers[d], &mut stores[d], op);
            exec_sale_op(&mut trackers[d], &mut stores[d], op);
            exec_loan_op(&mut trackers[d], &mut stores[d], op);
        }
    }

    // 2. Recolectar todos los eventos emitidos por todos los equipos
    let mut all_events = Vec::new();
    for store in &stores {
        all_events.extend(store.all_events().unwrap());
    }

    if all_events.is_empty() {
        return;
    }

    // 3. Distribuir con caos: lotes al azar, orden al azar, con duplicados (B18)
    distribute_events_with_chaos(&mut stores, &all_events, chaos_seed);

    // 4. Afirmar: todos los equipos terminan con el mismo state_hash (R1, R2, R26)
    let expected_hash = stores[0].state_hash().unwrap();
    for (idx, store) in stores.iter().enumerate().skip(1) {
        let h = store.state_hash().unwrap();
        assert_eq!(
            expected_hash, h,
            "El dispositivo {} divergió del dispositivo 0",
            idx
        );
    }

    // 5. Afirmar: rebuild no cambia el hash en ningún equipo
    for (idx, store) in stores.iter_mut().enumerate() {
        store.rebuild().unwrap();
        let h = store.state_hash().unwrap();
        assert_eq!(
            expected_hash, h,
            "Rebuild alteró el estado en el dispositivo {}",
            idx
        );
    }

    // 6. Afirmar: reimportar todo no cambia el hash ni aplica eventos nuevos
    for (idx, store) in stores.iter_mut().enumerate() {
        let applied = store.import(&all_events).unwrap();
        assert_eq!(
            applied, 0,
            "Reimportar no debe aplicar eventos nuevos en dispositivo {}",
            idx
        );
        let h = store.state_hash().unwrap();
        assert_eq!(
            expected_hash, h,
            "Reimportar alteró el estado en dispositivo {}",
            idx
        );
    }
}

proptest! {
    #![proptest_config(proptest::test_runner::Config {
        cases: std::env::var("PROPTEST_CASES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(256),
        ..proptest::test_runner::Config::default()
    })]

    #[test]
    fn equipos_convergen_en_el_mismo_estado_bajo_caos(
        device_ops in prop::collection::vec(
            prop::collection::vec(op_strategy(), 1..=30),
            2..=4,
        ),
        chaos_seed in any::<u64>(),
    ) {
        run_convergence_simulation(device_ops, chaos_seed);
    }
}
