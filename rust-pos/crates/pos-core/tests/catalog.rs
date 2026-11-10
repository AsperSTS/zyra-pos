//! Pruebas del catálogo, alta rápida y resolución de códigos en conflicto (R5–R12, R57, R67).

use pos_core::auth::{Actor, Role};
use pos_core::ops::{self, ProductInput};
use pos_core::queries::{get_product, list_code_conflicts, matches_by_code};
use pos_core::Store;

fn owner_actor() -> Actor {
    let now = pos_core::now_ms();
    Actor::new("usr-owner", "Dueño", Role::Owner, now).with_step_up(now)
}

fn cashier_actor() -> Actor {
    let now = pos_core::now_ms();
    Actor::new("usr-cajero", "Cajero", Role::Cashier, now)
}

fn sample_prod(name: &str, barcode: Option<&str>, cat: &str) -> ProductInput {
    ProductInput {
        id: None,
        barcode: barcode.map(|b| b.to_string()),
        internal_code: None,
        name: name.to_string(),
        category: Some(cat.to_string()),
        price_cents: 2500,
        cost_cents: Some(1500),
        unit: Some("PIEZA".to_string()),
        stock_min_milli: Some(5000),
        active: Some(true),
        barcodes: None,
        initial_stock_milli: Some(10000),
        sat_key: None,
        sat_unit: None,
    }
}

// R57
#[test]
fn dos_productos_de_categorias_distintas_pueden_compartir_codigo() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p1 = ops::upsert_product(
        &owner,
        &mut store,
        sample_prod("Carrito", Some("7500000000001"), "Juguetes"),
    )
    .unwrap();
    let p2 = ops::upsert_product(
        &owner,
        &mut store,
        sample_prod("Playera", Some("7500000000001"), "Ropa"),
    )
    .unwrap();

    let matches = matches_by_code(&store.conn, "7500000000001").unwrap();
    assert_eq!(matches.len(), 2);
    let names: Vec<_> = matches
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"CARRITO"));
    assert!(names.contains(&"PLAYERA"));

    let conflicts = list_code_conflicts(&store.conn).unwrap();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0]["barcode"], "7500000000001");
    assert_eq!(conflicts[0]["product_count"], 2);

    assert_ne!(p1["id"], p2["id"]);
}

// R57
#[test]
fn resolver_conflicto_de_codigo_asigna_codigo_exclusivo_al_elegido() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p1 = ops::upsert_product(
        &owner,
        &mut store,
        sample_prod("Jugo Naranja", Some("750111"), "Bebidas"),
    )
    .unwrap();
    let _p2 = ops::upsert_product(
        &owner,
        &mut store,
        sample_prod("Jugo Manzana", Some("750111"), "Bebidas"),
    )
    .unwrap();

    let p1_id = p1["id"].as_str().unwrap();
    assert_eq!(list_code_conflicts(&store.conn).unwrap().len(), 1);

    // Resolver asignando el código al producto 1
    ops::resolve_code_conflict(&owner, &mut store, "750111", p1_id).unwrap();

    let conflicts_after = list_code_conflicts(&store.conn).unwrap();
    assert_eq!(conflicts_after.len(), 0);

    let matches = matches_by_code(&store.conn, "750111").unwrap();
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0]["id"], p1_id);
}

// R57
#[test]
fn un_codigo_alterno_puede_ser_el_principal_de_otro() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p1 = ops::upsert_product(
        &owner,
        &mut store,
        sample_prod("Galleta Vainilla", Some("111"), "Abarrotes"),
    )
    .unwrap();
    let p2 = ops::upsert_product(
        &owner,
        &mut store,
        sample_prod("Galleta Chocolate", Some("222"), "Abarrotes"),
    )
    .unwrap();

    let p2_id = p2["id"].as_str().unwrap();
    ops::add_barcode(&owner, &mut store, p2_id, "111", "Presentación individual").unwrap();

    let matches = matches_by_code(&store.conn, "111").unwrap();
    assert_eq!(matches.len(), 2);
    let ids: Vec<_> = matches.iter().map(|p| p["id"].as_str().unwrap()).collect();
    assert!(ids.contains(&p1["id"].as_str().unwrap()));
    assert!(ids.contains(&p2_id));
}

// R57
#[test]
fn codigo_alterno_repetido_en_mismo_producto_da_error() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let p1 = ops::upsert_product(
        &owner,
        &mut store,
        sample_prod("Refresco 600ml", Some("333"), "Bebidas"),
    )
    .unwrap();
    let p1_id = p1["id"].as_str().unwrap();

    // Intentar asignar el mismo código principal como alterno
    let err1 = ops::add_barcode(&owner, &mut store, p1_id, "333", "Etiqueta").unwrap_err();
    assert!(err1.to_string().contains("ya es el código principal"));

    // Agregar código alterno válido
    ops::add_barcode(&owner, &mut store, p1_id, "444", "Lata").unwrap();

    // Intentar agregar el mismo código alterno otra vez
    let err2 = ops::add_barcode(&owner, &mut store, p1_id, "444", "Lata chica").unwrap_err();
    assert!(err2
        .to_string()
        .contains("ya está en la lista de códigos alternos"));
}

// R10, R11
#[test]
fn cajero_puede_crear_alta_rapida_con_codigo_interno_automatico() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let cashier = cashier_actor();

    // Cajero da de alta sin código de barras
    let res = ops::upsert_product(
        &cashier,
        &mut store,
        sample_prod("Tornillo 1/2 pulgada", None, "Ferreteria"),
    )
    .unwrap();
    let prod_id = res["id"].as_str().unwrap();

    let found = get_product(&store.conn, prod_id).unwrap().unwrap();
    let internal = found["internal_code"].as_str().unwrap();

    // R10: Código interno de 4 dígitos entre 1000 y 9999
    assert_eq!(internal.len(), 4);
    let code_num: i64 = internal.parse().unwrap();
    assert!((1000..=9999).contains(&code_num));

    // El barcode principal se fija al código interno si no se indicó código de barras
    assert_eq!(found["barcode"], internal);
}

// R57
#[test]
fn dos_equipos_sin_red_crean_mismo_codigo_y_al_sincronizar_hay_dos_productos_y_un_conflicto() {
    let mut dev_a = Store::open_memory("Caja A").unwrap();
    let mut dev_b = Store::open_memory("Caja B").unwrap();
    let owner = owner_actor();

    let p_a = ops::upsert_product(
        &owner,
        &mut dev_a,
        sample_prod("Papas Sal", Some("7509999999999"), "Snacks"),
    )
    .unwrap();
    let p_b = ops::upsert_product(
        &owner,
        &mut dev_b,
        sample_prod("Papas Fuego", Some("7509999999999"), "Snacks"),
    )
    .unwrap();

    assert_ne!(p_a["id"], p_b["id"]);

    // Sincronizar en ambos sentidos
    let events_a = dev_a.export_since(None, 0, 100).unwrap();
    let events_b = dev_b.export_since(None, 0, 100).unwrap();

    dev_b.import_applied(&events_a).unwrap();
    dev_a.import_applied(&events_b).unwrap();

    // R57: Ambos equipos conservan ambos productos y detectan el conflicto en la vista
    for conn in [&dev_a.conn, &dev_b.conn] {
        let matches = matches_by_code(conn, "7509999999999").unwrap();
        assert_eq!(matches.len(), 2);

        let conflicts = list_code_conflicts(conn).unwrap();
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0]["barcode"], "7509999999999");
        assert_eq!(conflicts[0]["product_count"], 2);
    }
}

// R12, R67
#[test]
fn campos_fiscales_sat_se_conservan_en_alta_y_edicion() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();

    let mut input = sample_prod("Caja de Gises", Some("750888"), "Papeleria");
    input.sat_key = Some("44121708".to_string());
    input.sat_unit = Some("H87".to_string());

    let res = ops::upsert_product(&owner, &mut store, input).unwrap();
    let prod_id = res["id"].as_str().unwrap();

    let (sat_k, sat_u): (Option<String>, Option<String>) = store
        .conn
        .query_row(
            "SELECT sat_key, sat_unit FROM products WHERE id = ?1",
            [prod_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();

    assert_eq!(sat_k.as_deref(), Some("44121708"));
    assert_eq!(sat_u.as_deref(), Some("H87"));
}

// R47, R48: un producto importado no tiene código interno, pero sigue siendo un producto existente
#[test]
fn el_cajero_no_puede_editar_un_producto_importado_sin_codigo_interno() {
    let mut store = Store::open_memory("Tienda").unwrap();
    store
        .emit_batch(
            None,
            vec![pos_core::NewEvent::new(
                pos_core::EventKind::ProductCreated.as_str(),
                serde_json::json!({
                    "product_id": "ELV-1",
                    "barcode": "7501",
                    "internal_code": null,
                    "name": "VELA",
                    "search_name": "VELA",
                    "category": "",
                    "unit": "PIEZA",
                    "price_cents": 2500,
                    "cost_cents": null,
                    "stock_min_milli": 5000,
                    "active": true,
                    "sat_key": null,
                    "sat_unit": null
                }),
            )],
        )
        .unwrap();

    let mut edicion = sample_prod("VELA", Some("7501"), "");
    edicion.id = Some("ELV-1".to_string());
    edicion.price_cents = 1; // intento de bajar el precio sin permiso de edición

    let err = ops::upsert_product(&cashier_actor(), &mut store, edicion.clone()).unwrap_err();
    assert!(err.to_string().to_lowercase().contains("permiso"), "{err}");
    assert!(ops::upsert_product(&owner_actor(), &mut store, edicion).is_ok());
}

// B7, R5: el lector o el cajero pueden mandar guiones, espacios o minúsculas
#[test]
fn buscar_por_codigo_con_guiones_espacios_o_minusculas_encuentra_el_producto() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();
    ops::upsert_product(
        &owner,
        &mut store,
        sample_prod("Cuaderno", Some("ABC-123 45"), "Papelería"),
    )
    .unwrap();

    for typed in ["ABC12345", "abc-123-45", " abc 12345 "] {
        let matches = matches_by_code(&store.conn, typed).unwrap();
        assert_eq!(matches.len(), 1, "no encontró con {typed:?}");
    }
}

// R12: un producto dado de baja no se ofrece al vender; solo aparece si se piden los inactivos
#[test]
fn listar_productos_oculta_los_inactivos_salvo_que_se_pidan() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();
    ops::upsert_product(
        &owner,
        &mut store,
        sample_prod("Activo", Some("111222333"), "A"),
    )
    .unwrap();
    let mut baja = sample_prod("Dado de baja", Some("444555666"), "A");
    baja.active = Some(false);
    ops::upsert_product(&owner, &mut store, baja).unwrap();

    let solo_activos = pos_core::queries::list_products(&store.conn, "", false, 50).unwrap();
    let nombres: Vec<_> = solo_activos
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(nombres, vec!["ACTIVO"]);

    let todos = pos_core::queries::list_products(&store.conn, "", true, 50).unwrap();
    assert_eq!(todos.len(), 2);
}

// R7: los filtros y totales de inventario cubren todo el catálogo, no una página
#[test]
fn filtros_y_totales_de_inventario_cuentan_todo_el_catalogo() {
    use pos_core::queries::{inventory_summary, list_products_filtered, StockFilter};
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();
    // 60 productos con stock 10 y mínimo 5 (costo 15.00)
    for i in 0..60 {
        let p = sample_prod(&format!("Normal {i:02}"), None, "A");
        ops::upsert_product(&owner, &mut store, p).unwrap();
    }
    // Uno bajo mínimo: stock 2, mínimo 5
    let mut bajo = sample_prod("Zzz bajo", None, "A");
    bajo.initial_stock_milli = Some(2000);
    ops::upsert_product(&owner, &mut store, bajo).unwrap();
    // Uno inactivo
    let mut baja = sample_prod("Zzz baja", None, "A");
    baja.active = Some(false);
    ops::upsert_product(&owner, &mut store, baja).unwrap();

    let low = list_products_filtered(&store.conn, "", false, StockFilter::Low, 50, None).unwrap();
    assert_eq!(low.len(), 1);
    assert_eq!(low[0]["name"], "ZZZ BAJO");
    let inactive =
        list_products_filtered(&store.conn, "", false, StockFilter::Inactive, 50, None).unwrap();
    assert_eq!(inactive.len(), 1);
    let oversold =
        list_products_filtered(&store.conn, "", false, StockFilter::Oversold, 50, None).unwrap();
    assert!(oversold.is_empty());

    let s = inventory_summary(&store.conn).unwrap();
    assert_eq!(s["count"], 61);
    assert_eq!(s["low"], 1);
    assert_eq!(s["oversold"], 0);
    // 60 × 10 × 15.00 + 2 × 15.00 = 9 030.00
    assert_eq!(s["value_cents"], 903_000);
}

// Español: el catálogo y los clientes salen en orden de diccionario (acentos y ñ)
#[test]
fn el_catalogo_y_los_clientes_se_ordenan_como_diccionario_en_espanol() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();
    for nombre in [
        "Pizza", "Piñata", "Zapato", "Café", "Cafetera", "Ángel", "Pinza", "Agua",
    ] {
        ops::upsert_product(&owner, &mut store, sample_prod(nombre, None, "Varios")).unwrap();
    }
    let nombres: Vec<String> = pos_core::queries::list_products(&store.conn, "", false, 50)
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        nombres,
        ["AGUA", "ÁNGEL", "CAFÉ", "CAFETERA", "PINZA", "PIÑATA", "PIZZA", "ZAPATO"]
    );

    // Con paginación por cursor el orden sigue igual entre páginas.
    let p1 =
        pos_core::queries::list_products_cursor(&store.conn, "", false, 3, None, None).unwrap();
    let last = p1.last().unwrap();
    let p2 = pos_core::queries::list_products_cursor(
        &store.conn,
        "",
        false,
        3,
        last["name"].as_str(),
        last["id"].as_str(),
    )
    .unwrap();
    let paginado: Vec<&str> = p1
        .iter()
        .chain(p2.iter())
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        paginado,
        ["AGUA", "ÁNGEL", "CAFÉ", "CAFETERA", "PINZA", "PIÑATA"]
    );

    for cliente in ["Zoila", "Ñandú", "Óscar", "Nora", "Álvaro"] {
        ops::upsert_customer(
            &owner,
            &mut store,
            ops::CustomerInput {
                name: cliente.into(),
                ..ops::CustomerInput::default()
            },
        )
        .unwrap();
    }
    let clientes: Vec<String> = pos_core::queries::list_customers(&store.conn, "")
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(clientes, ["Álvaro", "Nora", "Ñandú", "Óscar", "Zoila"]);
}

// Español: se busca sin importar acentos ni mayúsculas, en cualquier sentido
#[test]
fn la_busqueda_ignora_acentos_y_mayusculas_en_ambos_sentidos() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let owner = owner_actor();
    ops::upsert_product(
        &owner,
        &mut store,
        sample_prod("Piñata de José", None, "Fiestas"),
    )
    .unwrap();
    for q in ["pinata", "PIÑATA", "jose", "José", "piñ", "FIESTAS"] {
        let r = pos_core::queries::list_products(&store.conn, q, false, 10).unwrap();
        assert_eq!(r.len(), 1, "no encontró con {q:?}");
    }
}
