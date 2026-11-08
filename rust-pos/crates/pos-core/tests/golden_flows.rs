//! Red de seguridad para la migración del contrato de eventos (AUD4).
//!
//! Corre un escenario fijo de la tienda (ventas, pagos mixtos, fiado, abonos, cancelación, devolución,
//! caja, gastos, precios y stock) con reloj fijo, y calcula un digest canónico del ESTADO proyectado.
//! Los UUID se sustituyen por su orden de aparición en el log, así el digest no depende del azar.
//!
//! Si un cambio de forma de evento altera el estado, este digest cambia y la prueba falla.
//! El digest de referencia vive en `GOLDEN` y se verifica en cada paso de la migración.

use std::sync::Arc;

use pos_core::auth::Actor;
use pos_core::clock::FixedClock;
use pos_core::money::Cents;
use pos_core::ops::{
    self, CustomerInput, PaymentPartInput, ProductInput, ReceiveStockInput, SaleInput,
    SaleItemInput, PAYMENT_CASH, PAYMENT_CREDIT,
};
use pos_core::projections::PROJECTION_TABLES;
use pos_core::Store;
use rusqlite::types::ValueRef;
use sha2::{Digest, Sha256};

/// Digest de referencia del estado proyectado tras el escenario.
/// Actualizado en TS.4 tras corrección de B29 (corte con pagos mixtos R36) y B31 (folio de 5 dígitos R26).
const GOLDEN: &str = "efa7d8247f71208717f733b2b2fe3683e4b8b38e63b8b9f80436b4a10840410e";

const T0: i64 = 1_767_225_600_000; // 1 ene 2026, 00:00 UTC

fn producto(
    nombre: &str,
    codigo: &str,
    interno: &str,
    precio: i64,
    stock_unidades: i64,
) -> ProductInput {
    ProductInput {
        id: None,
        barcode: Some(codigo.to_string()),
        internal_code: Some(interno.to_string()),
        name: nombre.to_string(),
        category: Some("GENERAL".to_string()),
        price_cents: precio,
        cost_cents: Some(precio / 2),
        unit: Some("PIEZA".to_string()),
        stock_min_milli: Some(1000),
        active: Some(true),
        barcodes: None,
        initial_stock_milli: Some(stock_unidades * 1000),
        sat_key: None,
        sat_unit: None,
    }
}

fn item(product_id: &str, qty_milli: i64, precio: i64) -> SaleItemInput {
    SaleItemInput {
        product_id: Some(product_id.to_string()),
        code: None,
        name: None,
        qty_milli,
        unit_price_cents: precio,
        discount_cents: None,
        price_override_reason: None,
    }
}

fn venta(
    items: Vec<SaleItemInput>,
    metodo: &str,
    pagado: i64,
    pagos: Option<Vec<PaymentPartInput>>,
    cliente: Option<String>,
) -> SaleInput {
    SaleInput {
        items,
        payment_method: metodo.to_string(),
        paid_cents: pagado,
        payments: pagos,
        customer_id: cliente,
        discount_cents: 0,
        note: String::new(),
    }
}

/// Ejecuta el escenario completo. Devuelve el digest canónico del estado proyectado.
fn escenario() -> String {
    let clock = Arc::new(FixedClock::new(T0));
    let mut store = Store::open_memory_with_clock("golden", clock.clone()).unwrap();
    // La sesión (R59) se mide con el reloj del sistema; los eventos, con el reloj fijo del escenario.
    let owner_inicial: Actor = ops::setup_initial_owner(&mut store, "DUEÑO", None, "8306").unwrap();
    let ahora = pos_core::now_ms();
    let owner = Actor::new(
        &owner_inicial.user_id,
        "DUEÑO",
        pos_core::auth::Role::Owner,
        ahora,
    )
    .with_step_up(ahora);

    let pan = ops::upsert_product(
        &owner,
        &mut store,
        producto("PAN BLANCO", "7501", "1001", 1500, 20),
    )
    .unwrap();
    let leche = ops::upsert_product(
        &owner,
        &mut store,
        producto("LECHE 1L", "7502", "1002", 2800, 12),
    )
    .unwrap();
    let queso = ops::upsert_product(
        &owner,
        &mut store,
        producto("QUESO", "7503", "1003", 4500, 5),
    )
    .unwrap();
    let pan_id = pan["id"].as_str().unwrap().to_string();
    let leche_id = leche["id"].as_str().unwrap().to_string();
    let queso_id = queso["id"].as_str().unwrap().to_string();

    clock.advance(60_000);
    ops::open_cash(&owner, &mut store, 50_000, "Fondo inicial").unwrap();

    clock.advance(60_000);
    let v1 = ops::create_sale(
        &owner,
        &mut store,
        venta(
            vec![item(&pan_id, 2000, 1500), item(&leche_id, 1000, 2800)],
            PAYMENT_CASH,
            10_000,
            None,
            None,
        ),
    )
    .unwrap();

    clock.advance(60_000);
    let mixta = vec![
        PaymentPartInput {
            method: PAYMENT_CASH.to_string(),
            amount_cents: 2000,
            reference: None,
        },
        PaymentPartInput {
            method: "tarjeta".to_string(),
            amount_cents: 3000,
            reference: Some("AUT123".to_string()),
        },
    ];
    let v2 = ops::create_sale(
        &owner,
        &mut store,
        venta(
            vec![item(&queso_id, 1000, 4500)],
            "tarjeta",
            5000,
            Some(mixta),
            None,
        ),
    )
    .unwrap();

    clock.advance(60_000);
    let cliente = ops::upsert_customer(
        &owner,
        &mut store,
        CustomerInput {
            id: None,
            name: "MARIA LOPEZ".to_string(),
            phone: Some("5550001".to_string()),
            note: None,
            tax_id: None,
            tax_name: None,
            tax_zip: None,
            tax_regime: None,
        },
    )
    .unwrap();
    let cliente_id = cliente["id"].as_str().unwrap().to_string();

    clock.advance(60_000);
    let v3 = ops::create_sale(
        &owner,
        &mut store,
        venta(
            vec![item(&leche_id, 2000, 2800)],
            PAYMENT_CREDIT,
            0,
            None,
            Some(cliente_id.clone()),
        ),
    )
    .unwrap();

    clock.advance(60_000);
    ops::add_payment(&owner, &mut store, &cliente_id, 2000, PAYMENT_CASH, "Abono").unwrap();

    clock.advance(60_000);
    let v1_id = v1["id"].as_str().unwrap().to_string();
    ops::cancel_sale(&owner, &mut store, &v1_id, "Error de captura").unwrap();

    clock.advance(60_000);
    ops::change_price(&owner, &mut store, &pan_id, 1600, "ALL", "Inflación").unwrap();

    clock.advance(60_000);
    ops::receive_stock(
        &owner,
        &mut store,
        ReceiveStockInput {
            product_id: leche_id.clone(),
            qty_milli: 10_000,
            unit_cost_cents: Some(1500),
            price_strategy: None,
            new_price_cents: None,
            supplier: Some("LACTEOS SA".to_string()),
            reference: Some("FAC-9".to_string()),
            note: None,
            reason: None,
        },
    )
    .unwrap();

    clock.advance(60_000);
    ops::add_expense(&owner, &mut store, "INSUMOS", 1200, "Bolsas").unwrap();

    clock.advance(60_000);
    ops::add_cash_move(&owner, &mut store, "in", 5000, "Cambio extra").unwrap();

    let _ = v2;
    let _ = v3;

    clock.advance(60_000);
    ops::close_cash(&owner, &mut store, Some(Cents(51_000)), "Cierre del día").unwrap();

    digest_canonico(&store)
}

/// Digest del estado proyectado: UUID sustituidos por orden de aparición en el log.
fn digest_canonico(store: &Store) -> String {
    let mut mapa: Vec<String> = Vec::new();
    // El código corto del equipo es aleatorio y aparece en los folios: se sustituye por "SC".
    let codigo_corto = store.short_code.clone();
    // `asignar`: true al recorrer el log (orden fijo); false en las tablas, donde un UUID que no está
    // en el log se marca como "UUIDX" para no depender del orden de las filas.
    let mut ordinal_con = |texto: &str, asignar: bool| -> String {
        // Orden fijo: primero hash de PIN, luego UUID (por aparición), y el código corto al final.
        let texto = sustituir_hash_pin(texto);
        let mut salida = String::new();
        let mut resto = texto.as_str();
        while let Some(c) = resto.chars().next() {
            if resto.len() >= 36 && es_uuid(&resto.as_bytes()[..36]) {
                let uuid = resto[..36].to_string();
                match mapa.iter().position(|u| *u == uuid) {
                    Some(pos) => salida.push_str(&format!("ID{pos}")),
                    None if asignar => {
                        mapa.push(uuid.clone());
                        salida.push_str(&format!("ID{}", mapa.len() - 1));
                    }
                    None => salida.push_str("UUIDX"),
                }
                resto = &resto[36..];
            } else {
                salida.push(c);
                resto = &resto[c.len_utf8()..];
            }
        }
        if codigo_corto.is_empty() {
            salida
        } else {
            salida.replace(&codigo_corto, "SC")
        }
    };
    let mut ordinal = |texto: &str| ordinal_con(texto, true);

    // 1) Primero el log en orden de secuencia: fija el orden de aparición de los ids.
    let mut st = store
        .conn
        .prepare("SELECT device_id, store_id, actor_id, id, payload FROM events ORDER BY seq")
        .unwrap();
    let filas = st
        .query_map([], |r| {
            Ok([
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ])
        })
        .unwrap();
    for fila in filas {
        for campo in fila.unwrap() {
            ordinal(&campo);
        }
    }

    // 2) Estado: cada tabla proyectada, filas ordenadas después de sustituir ids.
    let mut texto_canonico = String::new();
    for tabla in PROJECTION_TABLES {
        let mut st = store
            .conn
            .prepare(&format!("SELECT * FROM {tabla}"))
            .unwrap();
        let columnas = st.column_count();
        let mut filas: Vec<String> = st
            .query_map([], |r| {
                let mut celdas = Vec::new();
                for i in 0..columnas {
                    let texto = match r.get_ref(i)? {
                        ValueRef::Null => "∅".to_string(),
                        ValueRef::Integer(n) => n.to_string(),
                        ValueRef::Real(x) => format!("{x:.6}"),
                        ValueRef::Text(t) => String::from_utf8_lossy(t).into_owned(),
                        ValueRef::Blob(b) => format!("blob{}", b.len()),
                    };
                    celdas.push(texto);
                }
                Ok(celdas.join("\u{1f}"))
            })
            .unwrap()
            .map(|f| f.unwrap())
            .collect();
        let filas: Vec<String> = filas
            .drain(..)
            .map(|f| ordinal_con(&f, false))
            .collect::<Vec<_>>();
        let mut filas = filas;
        filas.sort();
        texto_canonico.push_str(&format!("[{tabla}]\n"));
        for fila in filas {
            texto_canonico.push_str(&fila);
            texto_canonico.push('\n');
        }
    }
    if let Ok(ruta) = std::env::var("GOLDEN_DUMP") {
        let _ = std::fs::write(ruta, &texto_canonico);
    }
    let mut hasher = Sha256::new();
    hasher.update(texto_canonico.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// El PIN se guarda como `<hash hex>:<sal hex>` con sal aleatoria: se sustituye por "PINHASH".
fn sustituir_hash_pin(texto: &str) -> String {
    let mut out = String::new();
    let mut resto = texto;
    while let Some(pos) = resto.find(':') {
        let (antes, despues) = resto.split_at(pos);
        // Hex que termina justo antes de ':' y hex que empieza justo después.
        let hex_antes = antes.len()
            - antes
                .trim_end_matches(|c: char| c.is_ascii_hexdigit())
                .len();
        let hex_despues = despues[1..].len()
            - despues[1..]
                .trim_start_matches(|c: char| c.is_ascii_hexdigit())
                .len();
        if hex_antes >= 32 && hex_despues >= 16 {
            out.push_str(&antes[..antes.len() - hex_antes]);
            out.push_str("PINHASH");
            resto = &despues[1 + hex_despues..];
        } else {
            out.push_str(antes);
            out.push(':');
            resto = &despues[1..];
        }
    }
    out.push_str(resto);
    out
}

fn es_uuid(b: &[u8]) -> bool {
    // 8-4-4-4-12 dígitos hexadecimales separados por guiones.
    b.iter().enumerate().all(|(i, c)| match i {
        8 | 13 | 18 | 23 => *c == b'-',
        _ => c.is_ascii_hexdigit(),
    })
}

#[test]
fn el_escenario_es_determinista() {
    // Mismo escenario, dos corridas: el digest no depende del azar ni del orden de ejecución.
    let primero = escenario();
    if let Ok(ruta) = std::env::var("GOLDEN_DUMP") {
        std::env::set_var("GOLDEN_DUMP", format!("{ruta}.2"));
    }
    let segundo = escenario();
    assert_eq!(primero, segundo);
}

#[test]
fn el_estado_del_escenario_coincide_con_la_referencia() {
    let digest = escenario();
    if GOLDEN == "PENDIENTE" {
        panic!("GOLDEN sin fijar. Digest del código base: {digest}");
    }
    assert_eq!(
        digest, GOLDEN,
        "el estado proyectado cambió: la migración altera datos"
    );
}
