//! Insights y temporadas (T2.10 / T7.7).

use std::sync::Arc;

use pos_core::auth::{Actor, Role};
use pos_core::ops::{
    create_sale, open_cash, record_expense, upsert_product, ExpenseInput, PaymentPartInput,
    ProductInput, SaleInput, SaleItemInput, PAYMENT_CASH,
};
use pos_core::queries::insights::{fmt_money, plural};
use pos_core::queries::{all_insights, season_profile};
use pos_core::{Clock, FixedClock, Store};

const DAY: i64 = 86_400_000;
/// 2027-01-14 12:00 UTC.
const NOW: i64 = 1_799_928_000_000;

struct Escena {
    store: Store,
    clock: Arc<FixedClock>,
}

impl Escena {
    fn nueva(inicio: i64) -> Self {
        let clock = Arc::new(FixedClock::new(inicio));
        let mut store = Store::open_memory_with_clock("Tienda", clock.clone()).unwrap();
        open_cash(&Self::actor(&clock), &mut store, 100_000, "Apertura").unwrap();
        Self { store, clock }
    }

    fn actor(clock: &FixedClock) -> Actor {
        let now = clock.now_ms();
        Actor::new("usr-dueno", "Dueño", Role::Owner, now).with_step_up(now)
    }

    fn producto(
        &mut self,
        nombre: &str,
        categoria: &str,
        precio: i64,
        costo: i64,
        stock: i64,
    ) -> String {
        let r = upsert_product(
            &Self::actor(&self.clock),
            &mut self.store,
            ProductInput {
                name: nombre.into(),
                category: Some(categoria.into()),
                price_cents: precio,
                cost_cents: Some(costo),
                initial_stock_milli: Some(stock * 1000),
                ..ProductInput::default()
            },
        )
        .unwrap();
        r["id"].as_str().unwrap().to_string()
    }

    fn vender(&mut self, producto: &str, qty: i64, precio: i64, at: i64) {
        self.clock.set(at);
        create_sale(
            &Self::actor(&self.clock),
            &mut self.store,
            SaleInput {
                items: vec![SaleItemInput {
                    product_id: Some(producto.into()),
                    qty_milli: qty * 1000,
                    unit_price_cents: precio,
                    price_override_reason: Some("prueba".into()),
                    ..SaleItemInput::default()
                }],
                payment_method: PAYMENT_CASH.into(),
                paid_cents: precio * qty,
                payments: Some(vec![PaymentPartInput {
                    method: PAYMENT_CASH.into(),
                    amount_cents: precio * qty,
                    reference: None,
                }]),
                ..SaleInput::default()
            },
        )
        .unwrap();
    }
}

#[test]
fn formato_de_dinero_y_plurales() {
    assert_eq!(fmt_money(123_456), "$1,234.56");
    assert_eq!(fmt_money(5), "$0.05");
    assert_eq!(fmt_money(-250_000), "-$2,500.00");
    assert_eq!(plural(1, "cliente", "clientes"), "1 cliente");
    assert_eq!(plural(3, "cliente", "clientes"), "3 clientes");
}

#[test]
fn producto_con_precio_menor_al_costo_es_urgente() {
    let mut e = Escena::nueva(NOW - 40 * DAY);
    e.producto("Plumón", "Escolar", 800, 1000, 5);
    let r = all_insights(&e.store.conn, 30, NOW).unwrap();
    let i = r
        .iter()
        .find(|i| i.icon == "baja")
        .expect("insight de pérdida");
    assert_eq!(i.severity, "urgente");
    assert!(i.title.contains("1 producto se vende con pérdida"));
    assert!(i.detail.contains("PLUMÓN"));
}

#[test]
fn mercancia_sin_ventas_se_reporta_como_dinero_inmovilizado() {
    let mut e = Escena::nueva(NOW - 40 * DAY);
    e.producto("Cuaderno", "Escolar", 5000, 2500, 50); // 125 000 centavos parados
    let r = all_insights(&e.store.conn, 30, NOW).unwrap();
    let i = r
        .iter()
        .find(|i| i.icon == "hielo")
        .expect("insight de inventario parado");
    assert!(i.title.starts_with("$1,250.00"));
    assert_eq!(i.severity, "atencion");
}

#[test]
fn un_best_seller_agotado_es_urgente() {
    let mut e = Escena::nueva(NOW - 40 * DAY);
    let p = e.producto("Borrador", "Escolar", 1000, 400, 4);
    e.vender(&p, 4, 1000, NOW - 5 * DAY);
    let r = all_insights(&e.store.conn, 30, NOW).unwrap();
    let i = r
        .iter()
        .find(|i| i.icon == "inventario")
        .expect("insight de agotado");
    assert_eq!(i.severity, "urgente");
    assert_eq!(i.impact_cents, 4000);
}

#[test]
fn gastos_mayores_a_la_utilidad_son_urgentes_y_ordenan_primero() {
    let mut e = Escena::nueva(NOW - 40 * DAY);
    let p = e.producto("Libreta", "Escolar", 2000, 1500, 100);
    e.vender(&p, 2, 2000, NOW - 3 * DAY); // utilidad 1000
    e.clock.set(NOW - 2 * DAY);
    record_expense(
        &Escena::actor(&e.clock),
        &mut e.store,
        ExpenseInput {
            description: "Renta".into(),
            amount_cents: 500_000,
            category: None,
            recipient: None,
        },
    )
    .unwrap();
    let r = all_insights(&e.store.conn, 30, NOW).unwrap();
    assert_eq!(r[0].severity, "urgente");
    assert!(r
        .iter()
        .any(|i| i.icon == "alerta" && i.title.contains("pierde")));
    // Orden: ninguna severidad "bueno" antes de una "urgente".
    let pos = |s: &str| r.iter().position(|i| i.severity == s);
    if let (Some(u), Some(b)) = (pos("urgente"), pos("bueno")) {
        assert!(u < b);
    }
}

#[test]
fn el_producto_mas_rentable_se_destaca() {
    let mut e = Escena::nueva(NOW - 40 * DAY);
    let a = e.producto("Mochila", "Escolar", 10_000, 4_000, 20);
    let b = e.producto("Lápiz", "Escolar", 500, 400, 200);
    e.vender(&a, 2, 10_000, NOW - 2 * DAY);
    e.vender(&b, 10, 500, NOW - 2 * DAY);
    let r = all_insights(&e.store.conn, 30, NOW).unwrap();
    let i = r.iter().find(|i| i.icon == "estrella").unwrap();
    assert!(i.title.starts_with("MOCHILA"));
}

#[test]
fn una_base_vacia_no_genera_insights_ni_errores() {
    let e = Escena::nueva(NOW - DAY);
    assert!(all_insights(&e.store.conn, 30, NOW).unwrap().is_empty());
}

/// Días desde 1970-01-01 para una fecha civil (algoritmo de Hinnant).
fn epoch_ms(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    ((era * 146_097 + doe - 719_468) * 86_400 + 12 * 3600) * 1000
}

#[test]
fn temporadas_marcan_el_mes_fuerte_y_ignoran_el_mes_en_curso() {
    let mut e = Escena::nueva(epoch_ms(2026, 1, 1));
    let p = e.producto("Uniforme", "Escolar", 1000, 500, 100_000);
    // Ene–Ago 2026: ventas normales de 10 piezas, agosto (mes 8) con 60.
    for m in 1..=8 {
        let piezas = if m == 8 { 60 } else { 10 };
        let dia = if m == 1 { 3 } else { 15 };
        e.vender(&p, piezas, 1000, epoch_ms(2026, m, dia));
    }
    let now = epoch_ms(2026, 9, 10);
    let perfil = season_profile(&e.store.conn, now).unwrap();
    assert_eq!(perfil.complete_months, 8);
    let agosto = &perfil.months[7];
    assert_eq!(agosto.kind, "fuerte");
    assert_eq!(
        agosto.top_categories.first().map(|c| c.0.as_str()),
        Some("ESCOLAR")
    );
    assert_eq!(perfil.months[8].kind, "normal"); // septiembre: sin datos
    assert!(perfil.months[8].average_revenue_cents.is_none());
    assert!(perfil.months[0].index.unwrap() < 130.0);
}

#[test]
fn con_poca_historia_no_se_marcan_temporadas() {
    let mut e = Escena::nueva(epoch_ms(2026, 1, 1));
    let p = e.producto("Uniforme", "Escolar", 1000, 500, 100_000);
    e.vender(&p, 10, 1000, epoch_ms(2026, 1, 3));
    e.vender(&p, 90, 1000, epoch_ms(2026, 2, 15));
    let perfil = season_profile(&e.store.conn, epoch_ms(2026, 3, 10)).unwrap();
    assert!(perfil.months.iter().all(|m| m.kind == "normal"));
    assert!(perfil
        .notes
        .iter()
        .any(|n| n.contains("no se marcan temporadas")));
}

#[test]
fn sin_ventas_el_perfil_avisa_que_no_hay_historia() {
    let e = Escena::nueva(NOW - DAY);
    let perfil = season_profile(&e.store.conn, NOW).unwrap();
    assert_eq!(perfil.complete_months, 0);
    assert_eq!(perfil.months.len(), 12);
}
