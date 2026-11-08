//! Pruebas de reversión (R63, T7.6): compensaciones, vista previa y "ver cómo estaba".

use std::sync::Arc;

use pos_core::auth::{Actor, Role};
use pos_core::ops::{
    adjust_stock, change_price, revert_changes, upsert_product, AdjustStockInput, ProductInput,
    RevertInput,
};
use pos_core::queries::{get_current_stock, preview_revert, state_at, RevertFilter};
use pos_core::{Error, FixedClock, Store};

const T0: i64 = 1_800_000_000_000;

struct Escena {
    store: Store,
    clock: Arc<FixedClock>,
}

impl Escena {
    fn nueva() -> Self {
        let clock = Arc::new(FixedClock::new(T0));
        let store = Store::open_memory_with_clock("Tienda", clock.clone()).unwrap();
        Self { store, clock }
    }

    fn actor(&self, id: &str, role: Role) -> Actor {
        let now = self.clock.now_for_tests();
        Actor::new(id, id, role, now).with_step_up(now)
    }

    fn crear_producto(&mut self, nombre: &str, precio: i64, stock_unidades: i64) -> String {
        let dueno = self.actor("usr-dueno", Role::Owner);
        let r = upsert_product(
            &dueno,
            &mut self.store,
            ProductInput {
                name: nombre.into(),
                price_cents: precio,
                initial_stock_milli: Some(stock_unidades * 1000),
                ..ProductInput::default()
            },
        )
        .unwrap();
        r["id"].as_str().unwrap().to_string()
    }

    fn precio(&self, id: &str) -> i64 {
        self.store
            .conn
            .query_row(
                "SELECT price_cents FROM products WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn nombre(&self, id: &str) -> String {
        self.store
            .conn
            .query_row("SELECT name FROM products WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap()
    }

    fn avanzar(&self, ms: i64) {
        self.clock.advance(ms);
    }
}

trait Ahora {
    fn now_for_tests(&self) -> i64;
}
impl Ahora for FixedClock {
    fn now_for_tests(&self) -> i64 {
        use pos_core::Clock;
        self.now_ms()
    }
}

fn filtro_usuario(id: &str) -> RevertFilter {
    RevertFilter {
        actor_id: Some(id.into()),
        ..RevertFilter::default()
    }
}

fn entrada(filter: RevertFilter, motivo: &str) -> RevertInput {
    RevertInput {
        filter,
        reason: motivo.into(),
    }
}

// R63: Entregable de T7.6.
#[test]
fn revertir_20_cambios_de_precio_de_un_usuario_deja_los_precios_como_estaban() {
    let mut e = Escena::nueva();
    let ids: Vec<String> = (0..4)
        .map(|i| e.crear_producto(&format!("Producto {i}"), 1000 + i * 100, 10))
        .collect();
    let originales: Vec<i64> = ids.iter().map(|id| e.precio(id)).collect();
    let antes: Vec<String> = e
        .store
        .all_events()
        .unwrap()
        .into_iter()
        .map(|x| x.id)
        .collect();

    for n in 0..20 {
        e.avanzar(10);
        let admin = e.actor("usr-admin", Role::Admin);
        let id = &ids[n % 4];
        change_price(
            &admin,
            &mut e.store,
            id,
            5000 + n as i64 * 7,
            "ALL",
            "prueba",
        )
        .unwrap();
    }
    assert_ne!(e.precio(&ids[0]), originales[0]);

    e.avanzar(10);
    let dueno = e.actor("usr-dueno", Role::Owner);
    let r = revert_changes(
        &dueno,
        &mut e.store,
        entrada(filtro_usuario("usr-admin"), "Precios mal puestos"),
    )
    .unwrap();

    assert_eq!(r["reverted_events"], 20);
    for (id, original) in ids.iter().zip(&originales) {
        assert_eq!(e.precio(id), *original, "el precio vuelve al original");
    }
    // El log lo conserva todo: ningún evento se borra ni se reescribe.
    let despues: Vec<String> = e
        .store
        .all_events()
        .unwrap()
        .into_iter()
        .map(|x| x.id)
        .collect();
    assert!(antes.iter().all(|id| despues.contains(id)));
    assert!(despues.len() > antes.len() + 20);
    assert!(e
        .store
        .all_events()
        .unwrap()
        .iter()
        .any(|x| x.kind == "revert.applied"));
}

#[test]
fn una_segunda_reversion_no_encuentra_nada_que_deshacer() {
    let mut e = Escena::nueva();
    let id = e.crear_producto("Cuaderno", 2500, 5);
    e.avanzar(10);
    let admin = e.actor("usr-admin", Role::Admin);
    change_price(&admin, &mut e.store, &id, 3000, "ALL", "x").unwrap();
    e.avanzar(10);
    let dueno = e.actor("usr-dueno", Role::Owner);
    revert_changes(
        &dueno,
        &mut e.store,
        entrada(filtro_usuario("usr-admin"), "uno"),
    )
    .unwrap();

    let plan = preview_revert(&e.store, &filtro_usuario("usr-admin")).unwrap();
    assert!(plan.changes.is_empty());
    let otra = revert_changes(
        &dueno,
        &mut e.store,
        entrada(filtro_usuario("usr-admin"), "dos"),
    );
    assert!(otra.is_err());
    assert_eq!(e.precio(&id), 2500);
}

#[test]
fn solo_el_dueno_con_reautenticacion_reciente_puede_revertir() {
    let mut e = Escena::nueva();
    let id = e.crear_producto("Lápiz", 500, 5);
    e.avanzar(10);
    let admin = e.actor("usr-admin", Role::Admin);
    change_price(&admin, &mut e.store, &id, 700, "ALL", "x").unwrap();

    let r = revert_changes(
        &admin,
        &mut e.store,
        entrada(filtro_usuario("usr-admin"), "m"),
    );
    assert!(matches!(r, Err(Error::Permission(_))));

    let now = e.clock.now_for_tests();
    let sin_reauth = Actor::new("usr-dueno", "Dueño", Role::Owner, now);
    let r = revert_changes(
        &sin_reauth,
        &mut e.store,
        entrada(filtro_usuario("usr-admin"), "m"),
    );
    assert!(matches!(r, Err(Error::StepUpRequired)));
    assert_eq!(e.precio(&id), 700);
}

#[test]
fn revertir_exige_criterio_y_motivo() {
    let mut e = Escena::nueva();
    e.crear_producto("Goma", 300, 5);
    let dueno = e.actor("usr-dueno", Role::Owner);

    let sin_criterio = revert_changes(&dueno, &mut e.store, entrada(RevertFilter::default(), "m"));
    assert!(sin_criterio.is_err());
    let sin_motivo = revert_changes(
        &dueno,
        &mut e.store,
        entrada(filtro_usuario("usr-dueno"), "  "),
    );
    assert!(sin_motivo.is_err());
}

#[test]
fn revertir_un_ajuste_de_stock_deja_el_inventario_como_estaba() {
    let mut e = Escena::nueva();
    let id = e.crear_producto("Cinta", 1200, 10);
    e.avanzar(10);
    let admin = e.actor("usr-admin", Role::Admin);
    adjust_stock(
        &admin,
        &mut e.store,
        AdjustStockInput {
            product_id: id.clone(),
            counted_milli: 3000,
            note: None,
            reason: None,
        },
    )
    .unwrap();
    assert_eq!(get_current_stock(&e.store.conn, &id).unwrap(), 3000);

    e.avanzar(10);
    let dueno = e.actor("usr-dueno", Role::Owner);
    revert_changes(
        &dueno,
        &mut e.store,
        entrada(filtro_usuario("usr-admin"), "Conteo mal hecho"),
    )
    .unwrap();
    assert_eq!(get_current_stock(&e.store.conn, &id).unwrap(), 10_000);
}

#[test]
fn revertir_una_edicion_no_pisa_el_precio_que_otro_puso_despues() {
    let mut e = Escena::nueva();
    let id = e.crear_producto("Regla", 800, 5);
    e.avanzar(10);
    let admin = e.actor("usr-admin", Role::Admin);
    // El admin solo cambia el nombre; el precio no se toca.
    upsert_product(
        &admin,
        &mut e.store,
        ProductInput {
            id: Some(id.clone()),
            name: "Regla metálica".into(),
            price_cents: 800,
            ..ProductInput::default()
        },
    )
    .unwrap();
    e.avanzar(10);
    let dueno = e.actor("usr-dueno", Role::Owner);
    change_price(&dueno, &mut e.store, &id, 950, "ALL", "ajuste").unwrap();

    e.avanzar(10);
    revert_changes(
        &dueno,
        &mut e.store,
        entrada(filtro_usuario("usr-admin"), "Nombre mal"),
    )
    .unwrap();

    assert_eq!(e.nombre(&id), "REGLA");
    assert_eq!(e.precio(&id), 950, "el precio del dueño no se revierte");
}

#[test]
fn eventos_que_no_son_de_catalogo_no_se_revierten() {
    let mut e = Escena::nueva();
    e.crear_producto("Pegamento", 900, 5);
    let recibido = e
        .store
        .all_events()
        .unwrap()
        .into_iter()
        .find(|x| x.kind == "stock.received")
        .unwrap();
    let dueno = e.actor("usr-dueno", Role::Owner);
    let filtro = RevertFilter {
        event_ids: vec![recibido.id],
        ..RevertFilter::default()
    };
    let r = revert_changes(&dueno, &mut e.store, entrada(filtro, "m"));
    assert!(r.is_err());
}

#[test]
fn ver_como_estaba_reconstruye_el_estado_hasta_la_fecha_sin_tocar_el_actual() {
    let mut e = Escena::nueva();
    let id = e.crear_producto("Mochila", 4000, 6);
    let corte = e.clock.now_for_tests();
    e.avanzar(60_000);
    let admin = e.actor("usr-admin", Role::Admin);
    change_price(&admin, &mut e.store, &id, 4500, "ALL", "alza").unwrap();

    let antes = state_at(&e.store, corte).unwrap();
    assert_eq!(antes.len(), 1);
    assert_eq!(antes[0].price_cents, 4000);
    assert_eq!(antes[0].stock_milli, 6000);

    let despues = state_at(&e.store, corte + 120_000).unwrap();
    assert_eq!(despues[0].price_cents, 4500);
    assert_eq!(e.precio(&id), 4500, "la base real no cambia");
}
