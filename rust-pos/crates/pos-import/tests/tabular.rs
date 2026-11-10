//! Importación de catálogo y clientes desde CSV y Excel (T7.8).

use pos_core::queries::find_product;
use pos_core::{Actor, Role, Store};
use pos_import::tabular::{
    apply_catalog, apply_customers, catalog_fields, customer_fields, parse_money, parse_qty_milli,
    preview_catalog, preview_customers, read_table, suggest_mapping,
};

fn dueno() -> Actor {
    let now = pos_core::now_ms();
    Actor::new("usr-dueno", "Dueño", Role::Owner, now).with_step_up(now)
}

#[test]
fn los_montos_se_leen_con_formatos_de_mexico_y_europeo() {
    assert_eq!(parse_money("$1,234.50"), Some(123_450));
    assert_eq!(parse_money("12.5"), Some(1_250));
    assert_eq!(parse_money("12,5"), Some(1_250));
    assert_eq!(parse_money("1.234,50"), Some(123_450));
    assert_eq!(parse_money("1,234"), Some(123_400));
    assert_eq!(parse_money("0.005"), Some(1)); // mitad arriba
    assert_eq!(parse_money("10"), Some(1_000));
    assert_eq!(parse_money("-5"), None);
    assert_eq!(parse_money("abc"), None);
    assert_eq!(parse_money(""), None);
    assert_eq!(parse_money("99999999999999999999"), None);
}

#[test]
fn las_cantidades_aceptan_decimales_hasta_milesimas() {
    assert_eq!(parse_qty_milli("3"), Some(3_000));
    assert_eq!(parse_qty_milli("2.5"), Some(2_500));
    assert_eq!(parse_qty_milli("1.250"), Some(1_250));
    assert_eq!(parse_qty_milli("x"), None);
}

#[test]
fn csv_con_punto_y_coma_acentos_latin1_y_bom_se_lee_igual() {
    let utf8 = "\u{feff}Producto;Precio;Existencia\nCuaderno;35,50;10\n"
        .as_bytes()
        .to_vec();
    let t = read_table(&utf8, "lista.csv").unwrap();
    assert_eq!(t.headers, vec!["Producto", "Precio", "Existencia"]);
    assert_eq!(t.rows, vec![vec!["Cuaderno", "35,50", "10"]]);

    // "Categoría" en Latin-1: la í es el byte 0xED, no UTF-8 válido.
    let latin1 = b"Producto,Categor\xEDa\nLapiz,Papeleria\n".to_vec();
    assert_eq!(
        read_table(&latin1, "x.csv").unwrap().headers[1],
        "Categoría"
    );
}

#[test]
fn formatos_no_compatibles_o_vacios_se_rechazan_con_mensaje() {
    assert!(read_table(b"a", "datos.xls").unwrap_err().contains(".xlsx"));
    assert!(read_table(b"a", "datos.pdf").is_err());
    assert!(read_table(b"\n\n", "vacio.csv").is_err());
    assert!(read_table(b"no es un zip", "roto.xlsx").is_err());
}

#[test]
fn el_excel_se_lee_y_el_mapeo_se_propone_solo() {
    let bytes = std::fs::read("tests/fixtures/catalogo.xlsx").unwrap();
    let t = read_table(&bytes, "catalogo.xlsx").unwrap();
    assert_eq!(t.rows.len(), 3);
    let map = suggest_mapping(catalog_fields(), &t.headers);
    assert_eq!(map.get("name"), Some(&0));
    assert_eq!(map.get("barcode"), Some(&1));
    assert_eq!(map.get("price"), Some(&2));
    assert_eq!(map.get("stock"), Some(&4));
    assert_eq!(map.get("category"), Some(&5));

    let p = preview_catalog(&t, &map).unwrap();
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert_eq!(p.valid[0].price_cents, 3_550);
    assert_eq!(p.valid[0].barcode.as_deref(), Some("7501000000011"));
    assert_eq!(p.valid[1].price_cents, 600); // "$6.00"
    assert_eq!(p.valid[2].barcode, None);
}

#[test]
fn la_vista_previa_marca_errores_por_renglon_sin_perder_los_buenos() {
    let csv = "Nombre,Precio,Codigo\nA,10,111\n,10,222\nC,abc,333\nD,5,111\nE,7,555\n";
    let t = read_table(csv.as_bytes(), "x.csv").unwrap();
    let map = suggest_mapping(catalog_fields(), &t.headers);
    let p = preview_catalog(&t, &map).unwrap();
    assert_eq!(p.total, 5);
    assert_eq!(
        p.valid.iter().map(|r| r.line).collect::<Vec<_>>(),
        vec![2, 6]
    );
    let lines: Vec<_> = p.errors.iter().map(|e| e.line).collect();
    assert_eq!(lines, vec![3, 4, 5]);
    assert!(p.errors[2].message.contains("renglón 2"));
}

#[test]
fn sin_las_columnas_obligatorias_no_hay_vista_previa() {
    let t = read_table(b"Nombre\nA\n", "x.csv").unwrap();
    let map = suggest_mapping(catalog_fields(), &t.headers);
    assert!(preview_catalog(&t, &map).unwrap_err().contains("price"));
}

#[test]
fn importar_crea_y_al_repetir_actualiza_sin_tocar_el_inventario() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let csv = "Producto,Precio,Codigo,Existencia\nCuaderno,35,7501,10\nLapiz,6,7502,5\n";
    let t = read_table(csv.as_bytes(), "x.csv").unwrap();
    let map = suggest_mapping(catalog_fields(), &t.headers);
    let p = preview_catalog(&t, &map).unwrap();

    let r1 = apply_catalog(&dueno(), &mut store, &p.valid).unwrap();
    assert_eq!((r1.created, r1.updated), (2, 0));
    let id = find_product(&store.conn, "7501").unwrap().unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        pos_core::queries::get_current_stock(&store.conn, &id).unwrap(),
        10_000
    );

    // Segunda importación con precio nuevo: actualiza, no duplica ni suma inventario.
    let csv2 = "Producto,Precio,Codigo,Existencia\nCuaderno,40,7501,99\n";
    let t2 = read_table(csv2.as_bytes(), "x.csv").unwrap();
    let p2 = preview_catalog(&t2, &suggest_mapping(catalog_fields(), &t2.headers)).unwrap();
    let r2 = apply_catalog(&dueno(), &mut store, &p2.valid).unwrap();
    assert_eq!((r2.created, r2.updated), (0, 1));
    assert_eq!(
        pos_core::queries::get_current_stock(&store.conn, &id).unwrap(),
        10_000
    );
    let precio: i64 = store
        .conn
        .query_row(
            "SELECT price_cents FROM products WHERE id = ?1",
            [&id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(precio, 4_000);
    let total: i64 = store
        .conn
        .query_row("SELECT COUNT(*) FROM products", [], |r| r.get(0))
        .unwrap();
    assert_eq!(total, 2);
}

#[test]
fn solo_el_dueno_puede_importar() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let now = pos_core::now_ms();
    let cajero = Actor::new("usr-c", "Cajero", Role::Cashier, now);
    assert!(apply_catalog(&cajero, &mut store, &[]).is_err());
    assert!(apply_customers(&cajero, &mut store, &[]).is_err());
}

#[test]
fn clientes_se_importan_y_se_actualizan_por_telefono() {
    let mut store = Store::open_memory("Tienda").unwrap();
    let csv = "Cliente,Telefono,Notas\nMaría López,5551112222,frecuente\nJuan,,sin cel\nMaría L.,5551112222,dup\n";
    let t = read_table(csv.as_bytes(), "c.csv").unwrap();
    let map = suggest_mapping(customer_fields(), &t.headers);
    let p = preview_customers(&t, &map).unwrap();
    assert_eq!(p.valid.len(), 2);
    assert_eq!(p.errors.len(), 1);

    let r = apply_customers(&dueno(), &mut store, &p.valid).unwrap();
    assert_eq!((r.created, r.updated), (2, 0));
    let t2 = read_table(
        "Cliente,Telefono\nMaría López Ruiz,5551112222\n".as_bytes(),
        "c.csv",
    )
    .unwrap();
    let p2 = preview_customers(&t2, &suggest_mapping(customer_fields(), &t2.headers)).unwrap();
    let r2 = apply_customers(&dueno(), &mut store, &p2.valid).unwrap();
    assert_eq!((r2.created, r2.updated), (0, 1));
    let n: i64 = store
        .conn
        .query_row("SELECT COUNT(*) FROM customers", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 2);
}

// Español: Excel en Windows guarda en Windows-1252 (ñ, acentos, comillas tipográficas y guion largo)
#[test]
fn csv_de_excel_en_windows_1252_conserva_enie_acentos_y_signos() {
    // "Piñata – “grande”,Café" con ñ=F1, –=96, “=93, ”=94, é=E9
    let bytes = b"Producto,Nota\nPi\xF1ata \x96 \x93grande\x94,Caf\xE9\n".to_vec();
    let t = read_table(&bytes, "lista.csv").unwrap();
    assert_eq!(t.rows[0][0], "Piñata – “grande”");
    assert_eq!(t.rows[0][1], "Café");
}
