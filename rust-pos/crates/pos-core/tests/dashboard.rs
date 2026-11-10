//! Dashboard con comparaciones justas (T2.9 / T7.7).

use std::sync::Arc;

use pos_core::auth::{Actor, Role};
use pos_core::ops::{
    create_sale, open_cash, upsert_product, PaymentPartInput, ProductInput, SaleInput,
    SaleItemInput, PAYMENT_CASH,
};
use pos_core::queries::{dashboard, window_for, Period};
use pos_core::{Clock, FixedClock, Store};

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;
/// Jueves 2027-01-14 12:00 UTC: lejos de la medianoche local en México y en Europa.
const NOW: i64 = 1_799_928_000_000;

struct Escena {
    store: Store,
    clock: Arc<FixedClock>,
}

impl Escena {
    fn nueva(inicio: i64) -> Self {
        let clock = Arc::new(FixedClock::new(inicio));
        let mut store = Store::open_memory_with_clock("Tienda", clock.clone()).unwrap();
        let dueno = Self::actor(&clock);
        open_cash(&dueno, &mut store, 100_000, "Apertura").unwrap();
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
        costo: Option<i64>,
    ) -> String {
        let r = upsert_product(
            &Self::actor(&self.clock),
            &mut self.store,
            ProductInput {
                name: nombre.into(),
                category: Some(categoria.into()),
                price_cents: precio,
                cost_cents: costo,
                initial_stock_milli: Some(1_000_000),
                ..ProductInput::default()
            },
        )
        .unwrap();
        r["id"].as_str().unwrap().to_string()
    }

    /// Vende una pieza en el momento `at` (ms).
    fn vender(&mut self, producto: &str, precio: i64, at: i64) {
        self.clock.set(at);
        create_sale(
            &Self::actor(&self.clock),
            &mut self.store,
            SaleInput {
                items: vec![SaleItemInput {
                    product_id: Some(producto.into()),
                    qty_milli: 1000,
                    unit_price_cents: precio,
                    price_override_reason: Some("prueba de dashboard".into()),
                    ..SaleItemInput::default()
                }],
                payment_method: PAYMENT_CASH.into(),
                paid_cents: precio,
                payments: Some(vec![PaymentPartInput {
                    method: PAYMENT_CASH.into(),
                    amount_cents: precio,
                    reference: None,
                }]),
                ..SaleInput::default()
            },
        )
        .unwrap();
    }
}

// T2.9: hoy a medias se compara con el mismo tramo de ayer, no con ayer completo.
#[test]
fn hoy_se_compara_contra_el_mismo_tramo_de_ayer() {
    let mut e = Escena::nueva(NOW - 6 * DAY);
    let p = e.producto("Cuaderno", "Papelería", 10_000, Some(6_000));
    e.vender(&p, 10_000, NOW - 5 * DAY); // el negocio ya tenía historial
    e.vender(&p, 10_000, NOW - DAY - HOUR); // ayer, dentro del tramo
    e.vender(&p, 5_000, NOW - DAY + 2 * HOUR); // ayer, después de esta hora: no cuenta
    e.vender(&p, 12_000, NOW - HOUR); // hoy
    e.clock.set(NOW);

    let d = dashboard(&e.store.conn, Period::Today, NOW, true).unwrap();
    assert_eq!(d.revenue.value, 12_000);
    assert_eq!(d.revenue.previous, 10_000);
    assert!((d.revenue.change_pct.unwrap() - 20.0).abs() < 0.01);
    assert_eq!(d.tickets.value, 1);
}

#[test]
fn si_antes_no_hubo_ventas_no_se_enseña_tendencia() {
    let mut e = Escena::nueva(NOW - 60 * DAY);
    let p = e.producto("Lápiz", "Papelería", 500, None);
    e.vender(&p, 500, NOW - 50 * DAY); // el negocio ya existía
    e.vender(&p, 500, NOW - HOUR);
    let d = dashboard(&e.store.conn, Period::Today, NOW, false).unwrap();
    assert!(d.comparable);
    assert_eq!(d.revenue.previous, 0);
    assert_eq!(d.revenue.change_pct, None);
}

#[test]
fn con_registro_incompleto_del_periodo_anterior_no_hay_porcentajes() {
    let mut e = Escena::nueva(NOW - DAY);
    let p = e.producto("Goma", "Papelería", 300, None);
    e.vender(&p, 300, NOW - DAY - HOUR + 2 * HOUR); // primera venta del negocio, hoy-ish
    e.vender(&p, 300, NOW - HOUR);
    let d = dashboard(&e.store.conn, Period::Today, NOW, false).unwrap();
    assert!(!d.comparable);
    assert_eq!(d.revenue.change_pct, None);
}

#[test]
fn la_utilidad_solo_la_ve_quien_puede_ver_reportes() {
    let mut e = Escena::nueva(NOW - 3 * HOUR);
    let p = e.producto("Mochila", "Escolar", 10_000, Some(6_000));
    e.vender(&p, 10_000, NOW - HOUR);

    let sin = dashboard(&e.store.conn, Period::Today, NOW, false).unwrap();
    assert!(sin.profit.is_none() && sin.margin_pct.is_none());
    assert!(sin.top_products.iter().all(|t| t.profit_cents.is_none()));

    let con = dashboard(&e.store.conn, Period::Today, NOW, true).unwrap();
    assert_eq!(con.profit.unwrap().value, 4_000);
    assert!((con.margin_pct.unwrap() - 40.0).abs() < 0.01);
    assert!((con.cost_coverage_pct.unwrap() - 100.0).abs() < 0.01);
}

#[test]
fn las_categorias_menores_se_agrupan_en_otras() {
    let mut e = Escena::nueva(NOW - 3 * HOUR);
    for i in 0..6 {
        let p = e.producto(
            &format!("Art {i}"),
            &format!("Cat {i}"),
            1_000 + i * 100,
            None,
        );
        e.vender(&p, 1_000 + i * 100, NOW - HOUR + i);
    }
    let d = dashboard(&e.store.conn, Period::Today, NOW, false).unwrap();
    assert_eq!(d.categories.len(), 5);
    assert_eq!(d.categories.last().unwrap().name, "Otras");
    let suma: f64 = d.categories.iter().map(|c| c.share_pct).sum();
    assert!((suma - 100.0).abs() < 0.01);
}

#[test]
fn la_grafica_de_hoy_marca_la_hora_actual_y_la_de_semana_tiene_7_dias() {
    let mut e = Escena::nueva(NOW - 3 * HOUR);
    let p = e.producto("Regla", "Escolar", 800, None);
    e.vender(&p, 800, NOW - HOUR);

    let hoy = dashboard(&e.store.conn, Period::Today, NOW, false).unwrap();
    assert_eq!(hoy.series.iter().filter(|s| s.is_current).count(), 1);
    assert_eq!(hoy.series.iter().map(|s| s.value_cents).sum::<i64>(), 800);
    assert!(hoy.busiest_hour.is_some());

    let sem = dashboard(&e.store.conn, Period::Week, NOW, false).unwrap();
    assert_eq!(sem.series.len(), 7);
    assert_eq!(sem.series.iter().map(|s| s.value_cents).sum::<i64>(), 800);
    let anio = dashboard(&e.store.conn, Period::Year, NOW, false).unwrap();
    assert_eq!(anio.series.len(), 12);
}

#[test]
fn las_ventanas_nunca_se_traslapan_con_el_periodo_actual() {
    let e = Escena::nueva(NOW - HOUR);
    for p in [Period::Today, Period::Week, Period::Month, Period::Year] {
        let w = window_for(&e.store.conn, p, NOW).unwrap();
        assert!(w.previous_start < w.start, "{p:?}");
        assert!(w.previous_end <= w.start, "{p:?}");
        assert!(w.start <= w.end, "{p:?}");
    }
}

#[test]
fn un_periodo_desconocido_se_rechaza() {
    assert!(Period::parse("siempre").is_err());
    assert_eq!(Period::parse("semana").unwrap(), Period::Week);
}

// R23, B29: el efectivo recibido incluye el cambio; las formas de pago muestran lo cobrado
#[test]
fn formas_de_pago_descuentan_el_cambio_del_efectivo_recibido() {
    let mut e = Escena::nueva(NOW - DAY);
    let p = e.producto("Refresco", "Bebidas", 2_200, Some(1_500));
    e.clock.set(NOW - HOUR);
    create_sale(
        &Escena::actor(&e.clock),
        &mut e.store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(p),
                qty_milli: 1000,
                unit_price_cents: 2_200,
                ..SaleItemInput::default()
            }],
            payment_method: PAYMENT_CASH.into(),
            paid_cents: 10_000,
            payments: Some(vec![PaymentPartInput {
                method: PAYMENT_CASH.into(),
                amount_cents: 10_000,
                reference: None,
            }]),
            ..SaleInput::default()
        },
    )
    .unwrap();
    e.clock.set(NOW);

    let d = dashboard(&e.store.conn, Period::Today, NOW, true).unwrap();
    let efectivo = d.payments.iter().find(|p| p.method == "efectivo").unwrap();
    assert_eq!(efectivo.total_cents, 2_200);
}
