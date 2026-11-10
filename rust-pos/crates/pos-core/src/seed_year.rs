//! Un año de operación inventada, para ver la app con datos de verdad (T2.13 / T7.7, R54).
//!
//! Es **determinista** en lo que importa (importes, fechas, cantidades): la misma semilla produce
//! las mismas ventas; solo los ids internos son aleatorios. Genera ventas con
//! picos (fin de semana, diciembre, 10 de mayo) y crecimiento, resurtidos con alzas de
//! costo, mermas, gastos, fiados con abonos, devoluciones y cortes de caja. Opcional: una tienda real arranca vacía (R54).
//! Todo pasa por las operaciones normales, así que el log queda igual que uno real.

use std::sync::Arc;

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

use crate::auth::{Actor, Role};
use crate::clock::{Clock, FixedClock};
use crate::error::Result;
use crate::ops::credits::today_iso_from_ms;
use crate::ops::{
    add_credit_payment, close_cash, create_flexible_credit, create_sale, loss_stock, open_cash,
    receive_stock, record_expense, register_refund, upsert_customer, upsert_product,
    CreditPaymentInput, CustomerInput, ExpenseInput, FlexibleCreditInput, LossStockInput,
    PaymentPartInput, ProductInput, ReceiveStockInput, RefundItemInput, RegisterRefundInput,
    SaleInput, SaleItemInput, PAYMENT_CARD, PAYMENT_CASH,
};
use crate::queries::get_current_stock;
use crate::seed_year_catalog::CATALOG;
use crate::store::Store;

const DAY: i64 = 86_400_000;
const HOUR: i64 = 3_600_000;
const RESTOCK_BELOW_MILLI: i64 = 8_000;
const RESTOCK_QTY: i64 = 40;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct DemoYearSummary {
    pub days: u32,
    pub sales: usize,
    pub restocks: usize,
    pub expenses: usize,
    pub credits: usize,
    pub credit_payments: usize,
    pub refunds: usize,
}

struct Ctx<'a> {
    store: &'a mut Store,
    clock: Arc<FixedClock>,
    rng: StdRng,
    ids: Vec<String>,
    customers: Vec<String>,
    /// Fiados abiertos: (id, saldo pendiente).
    credits: Vec<(String, i64)>,
    sale_ids: Vec<String>,
    summary: DemoYearSummary,
}

impl Ctx<'_> {
    fn actor(&self) -> Actor {
        let now = self.clock.now_ms();
        Actor::new("demo-dueno", "Dueño demo", Role::Owner, now).with_step_up(now)
    }

    fn at(&self, ms: i64) {
        self.clock.set(ms);
    }
}

/// 0 = lunes … 6 = domingo (el 1-ene-1970 fue jueves).
fn weekday(ms: i64) -> i64 {
    (ms.div_euclid(DAY) + 3).rem_euclid(7)
}

fn sales_for_day(ctx: &mut Ctx<'_>, ms: i64, progress: f64) -> i64 {
    let iso = today_iso_from_ms(ms);
    let mut n = 6.0 + progress * 4.0;
    if weekday(ms) >= 4 && weekday(ms) <= 5 {
        n += 4.0; // viernes y sábado
    }
    let month_day = iso.get(5..).unwrap_or_default();
    if month_day.starts_with("12-") || month_day == "05-10" {
        n += 6.0;
    }
    let jitter: f64 = ctx.rng.random_range(-0.2..0.2);
    (n * (1.0 + jitter)).round() as i64
}

fn sell_once(ctx: &mut Ctx<'_>, when: i64) {
    ctx.at(when);
    let lines = ctx.rng.random_range(1..=3);
    let mut items = Vec::new();
    let mut total = 0;
    for _ in 0..lines {
        let idx = ctx.rng.random_range(0..CATALOG.len());
        let qty = ctx.rng.random_range(1..=2);
        if let (Some(id), Some(def)) = (ctx.ids.get(idx), CATALOG.get(idx)) {
            total += def.2 * qty;
            items.push(SaleItemInput {
                product_id: Some(id.clone()),
                qty_milli: qty * 1000,
                unit_price_cents: def.2,
                ..SaleItemInput::default()
            });
        }
    }
    let method = if ctx.rng.random_bool(0.3) {
        PAYMENT_CARD
    } else {
        PAYMENT_CASH
    };
    let input = SaleInput {
        items,
        payment_method: method.into(),
        paid_cents: total,
        payments: Some(vec![PaymentPartInput {
            method: method.into(),
            amount_cents: total,
            reference: None,
        }]),
        ..SaleInput::default()
    };
    if let Ok(sale) = create_sale(&ctx.actor(), ctx.store, input) {
        ctx.summary.sales += 1;
        if let Some(id) = sale["id"].as_str() {
            ctx.sale_ids.push(id.to_string());
        }
    }
}

fn restock(ctx: &mut Ctx<'_>, when: i64, cost_drift_pct: i64) {
    ctx.at(when);
    for (idx, id) in ctx.ids.clone().iter().enumerate() {
        let stock = get_current_stock(&ctx.store.conn, id).unwrap_or(0);
        let Some(def) = CATALOG.get(idx) else {
            continue;
        };
        if stock >= RESTOCK_BELOW_MILLI {
            continue;
        }
        let cost = def.3 * (100 + cost_drift_pct) / 100;
        let input = ReceiveStockInput {
            product_id: id.clone(),
            qty_milli: RESTOCK_QTY * 1000,
            unit_cost_cents: Some(cost),
            price_strategy: None,
            new_price_cents: None,
            supplier: Some("Proveedor demo".into()),
            reference: None,
            note: None,
            reason: None,
        };
        if receive_stock(&ctx.actor(), ctx.store, input).is_ok() {
            ctx.summary.restocks += 1;
        }
    }
}

fn expense(ctx: &mut Ctx<'_>, when: i64, what: &str, cents: i64) {
    ctx.at(when);
    let input = ExpenseInput {
        description: what.into(),
        amount_cents: cents,
        category: None,
        recipient: None,
    };
    if record_expense(&ctx.actor(), ctx.store, input).is_ok() {
        ctx.summary.expenses += 1;
    }
}

fn run_day(ctx: &mut Ctx<'_>, day: u32, days: u32, base: i64, drift: i64) {
    let t0 = base + i64::from(day) * DAY + 9 * HOUR;
    ctx.at(t0);
    let _ = open_cash(&ctx.actor(), ctx.store, 100_000, "Apertura demo");
    let count = sales_for_day(ctx, t0, f64::from(day) / f64::from(days.max(1)));
    for i in 0..count {
        let hour = 9 * HOUR + (i * 11 * HOUR) / count.max(1) + ctx.rng.random_range(0..HOUR / 2);
        sell_once(ctx, base + i64::from(day) * DAY + hour);
    }
    let evening = base + i64::from(day) * DAY + 20 * HOUR + 30 * 60_000;
    if day % 30 == 1 {
        expense(ctx, evening, "RENTA DEL LOCAL", 350_000);
    }
    if day % 7 == 3 {
        let extra: i64 = ctx.rng.random_range(0..30_000);
        expense(ctx, evening, "LUZ Y AGUA", 60_000 + extra);
    }
    if ctx.rng.random_bool(0.1) {
        merma(ctx, evening);
    }
    credit_activity(ctx, evening - HOUR);
    maybe_refund(ctx, evening - 2 * HOUR);
    restock(ctx, evening, drift);
    ctx.at(evening + 30 * 60_000);
    let _ = close_cash(&ctx.actor(), ctx.store, None, "Corte demo");
}

fn merma(ctx: &mut Ctx<'_>, when: i64) {
    ctx.at(when);
    let idx = ctx.rng.random_range(0..ctx.ids.len());
    if let Some(id) = ctx.ids.get(idx) {
        let input = LossStockInput {
            product_id: id.clone(),
            qty_milli: 1000,
            reason: Some("merma".into()),
            note: None,
        };
        let _ = loss_stock(&ctx.actor(), ctx.store, input);
    }
}

const CUSTOMER_NAMES: &[&str] = &[
    "María López",
    "José Hernández",
    "Ana Martínez",
    "Luis García",
    "Carmen Pérez",
    "Pedro Sánchez",
    "Laura Ramírez",
    "Jorge Torres",
];

fn seed_customers(ctx: &mut Ctx<'_>) -> Result<Vec<String>> {
    let mut ids = Vec::new();
    for (i, name) in CUSTOMER_NAMES.iter().enumerate() {
        let input = CustomerInput {
            name: (*name).into(),
            phone: Some(format!("55500000{i:02}")),
            ..CustomerInput::default()
        };
        let created = upsert_customer(&ctx.actor(), ctx.store, input)?;
        ids.push(created["id"].as_str().unwrap_or_default().to_string());
    }
    Ok(ids)
}

/// Fiados nuevos de clientes conocidos y abonos a los abiertos: unos se liquidan y otros quedan debiendo.
fn credit_activity(ctx: &mut Ctx<'_>, when: i64) {
    ctx.at(when);
    if ctx.rng.random_bool(0.3) && !ctx.customers.is_empty() {
        let idx = ctx.rng.random_range(0..ctx.customers.len());
        let amount: i64 = ctx.rng.random_range(5_000..40_000);
        let input = FlexibleCreditInput {
            customer_id: ctx.customers.get(idx).cloned().unwrap_or_default(),
            amount_cents: amount,
            notes: Some("Fiado demo".into()),
        };
        if let Ok(opened) = create_flexible_credit(&ctx.actor(), ctx.store, input) {
            if let Some(id) = opened["creditId"].as_str() {
                ctx.credits.push((id.to_string(), amount));
                ctx.summary.credits += 1;
            }
        }
    }
    pay_credits(ctx);
}

fn pay_credits(ctx: &mut Ctx<'_>) {
    for i in 0..ctx.credits.len() {
        if !ctx.rng.random_bool(0.15) {
            continue;
        }
        let Some((id, pending)) = ctx.credits.get(i).cloned() else {
            continue;
        };
        // Abonos de un tercio o del saldo completo (liquida).
        let pay = if ctx.rng.random_bool(0.4) {
            pending
        } else {
            (pending / 3).max(100).min(pending)
        };
        let input = CreditPaymentInput {
            credit_id: id,
            amount_cents: pay,
            method: None,
            note: None,
        };
        if add_credit_payment(&ctx.actor(), ctx.store, input).is_ok() {
            ctx.summary.credit_payments += 1;
            if let Some(entry) = ctx.credits.get_mut(i) {
                entry.1 -= pay;
            }
        }
    }
    ctx.credits.retain(|(_, pending)| *pending > 0);
}

/// Devolución de una pieza de una venta anterior; casi siempre regresa al inventario.
fn maybe_refund(ctx: &mut Ctx<'_>, when: i64) {
    if ctx.sale_ids.is_empty() || !ctx.rng.random_bool(0.08) {
        return;
    }
    ctx.at(when);
    let idx = ctx.rng.random_range(0..ctx.sale_ids.len());
    let sale_id = ctx.sale_ids.swap_remove(idx);
    let item: Option<String> = ctx
        .store
        .conn
        .query_row(
            "SELECT id FROM sale_items WHERE sale_id = ?1 LIMIT 1",
            [&sale_id],
            |r| r.get(0),
        )
        .ok();
    let Some(sale_item_id) = item else { return };
    let input = RegisterRefundInput {
        sale_id,
        items: vec![RefundItemInput {
            sale_item_id,
            qty_milli: 1000,
            restock: ctx.rng.random_bool(0.85),
        }],
        reason: "Devolución demo".into(),
        reason_code: None,
        method: None,
    };
    if register_refund(&ctx.actor(), ctx.store, input).is_ok() {
        ctx.summary.refunds += 1;
    }
}

/// Genera `days` días de operación terminando en el reloj actual del `store`.
pub fn seed_demo_year(store: &mut Store, days: u32, seed: u64) -> Result<DemoYearSummary> {
    let original: Arc<dyn Clock> = store.clock.clone();
    let base = original.now_ms() - i64::from(days) * DAY;
    let clock = Arc::new(FixedClock::new(base));
    store.set_clock(clock.clone());
    let result = generate(store, clock, days, seed, base);
    store.set_clock(original);
    result
}

fn generate(
    store: &mut Store,
    clock: Arc<FixedClock>,
    days: u32,
    seed: u64,
    base: i64,
) -> Result<DemoYearSummary> {
    let mut ctx = Ctx {
        store,
        clock,
        rng: StdRng::seed_from_u64(seed),
        ids: Vec::new(),
        customers: Vec::new(),
        credits: Vec::new(),
        sale_ids: Vec::new(),
        summary: DemoYearSummary {
            days,
            ..DemoYearSummary::default()
        },
    };
    for (name, category, price, cost) in CATALOG {
        let created = upsert_product(
            &ctx.actor(),
            ctx.store,
            ProductInput {
                name: (*name).into(),
                category: Some((*category).into()),
                price_cents: *price,
                cost_cents: Some(*cost),
                initial_stock_milli: Some(RESTOCK_QTY * 1000),
                ..ProductInput::default()
            },
        )?;
        ctx.ids
            .push(created["id"].as_str().unwrap_or_default().to_string());
    }
    ctx.customers = seed_customers(&mut ctx)?;
    for day in 0..days {
        // El costo sube 6 % cada 90 días, como pasa con los proveedores.
        let drift = i64::from(day / 90) * 6;
        run_day(&mut ctx, day, days, base, drift);
    }
    Ok(ctx.summary)
}
