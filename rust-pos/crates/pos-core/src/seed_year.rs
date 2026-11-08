//! Un año de operación inventada, para ver la app con datos de verdad (T2.13 / T7.7, R54).
//!
//! Es **determinista** en lo que importa (importes, fechas, cantidades): la misma semilla produce
//! las mismas ventas; solo los ids internos son aleatorios. Genera ventas con
//! picos (fin de semana, diciembre, 10 de mayo) y crecimiento, resurtidos con alzas de
//! costo, mermas, gastos y cortes de caja. Opcional: una tienda real arranca vacía (R54).
//! Todo pasa por las operaciones normales, así que el log queda igual que uno real.

use std::sync::Arc;

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

use crate::auth::{Actor, Role};
use crate::clock::{Clock, FixedClock};
use crate::error::Result;
use crate::ops::credits::today_iso_from_ms;
use crate::ops::{
    close_cash, create_sale, loss_stock, open_cash, receive_stock, record_expense, upsert_product,
    ExpenseInput, LossStockInput, PaymentPartInput, ProductInput, ReceiveStockInput, SaleInput,
    SaleItemInput, PAYMENT_CARD, PAYMENT_CASH,
};
use crate::queries::get_current_stock;
use crate::store::Store;

const DAY: i64 = 86_400_000;
const HOUR: i64 = 3_600_000;
const RESTOCK_BELOW_MILLI: i64 = 8_000;
const RESTOCK_QTY: i64 = 40;

/// (nombre, categoría, precio, costo) en centavos.
const CATALOG: &[(&str, &str, i64, i64)] = &[
    ("CUADERNO PROFESIONAL", "Papelería", 3500, 2200),
    ("LÁPIZ HB", "Papelería", 600, 300),
    ("PLUMA AZUL", "Papelería", 800, 450),
    ("BORRADOR", "Papelería", 500, 250),
    ("COLORES 12 PZAS", "Papelería", 4500, 2800),
    ("PEGAMENTO BARRA", "Papelería", 1800, 1000),
    ("TIJERAS", "Papelería", 2500, 1500),
    ("MOCHILA ESCOLAR", "Escolar", 29900, 18000),
    ("UNIFORME POLO", "Escolar", 19900, 12500),
    ("LONCHERA", "Escolar", 15900, 9500),
    ("REFRESCO 600 ML", "Bebidas", 2200, 1600),
    ("AGUA 1 L", "Bebidas", 1500, 900),
    ("JUGO 250 ML", "Bebidas", 1400, 900),
    ("SABRITAS 45 G", "Botanas", 1800, 1300),
    ("GALLETAS", "Botanas", 1600, 1100),
    ("CHICLES", "Botanas", 500, 300),
    ("PILAS AA", "Variedades", 4500, 3000),
    ("LLAVERO", "Variedades", 3000, 1500),
    ("BOLSA REGALO", "Regalos", 2500, 1200),
    ("TARJETA FELICITACIÓN", "Regalos", 3500, 1800),
    ("PELUCHE", "Regalos", 18900, 11000),
    ("GLOBO METÁLICO", "Regalos", 6500, 3500),
    ("VELA CUMPLEAÑOS", "Regalos", 1200, 600),
    ("CINTA ADHESIVA", "Papelería", 1900, 1100),
];

#[derive(Debug, Default, PartialEq, Eq)]
pub struct DemoYearSummary {
    pub days: u32,
    pub sales: usize,
    pub restocks: usize,
    pub expenses: usize,
}

struct Ctx<'a> {
    store: &'a mut Store,
    clock: Arc<FixedClock>,
    rng: StdRng,
    ids: Vec<String>,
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
    if create_sale(&ctx.actor(), ctx.store, input).is_ok() {
        ctx.summary.sales += 1;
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
    for day in 0..days {
        // El costo sube 6 % cada 90 días, como pasa con los proveedores.
        let drift = i64::from(day / 90) * 6;
        run_day(&mut ctx, day, days, base, drift);
    }
    Ok(ctx.summary)
}
