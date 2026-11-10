//! Pruebas para generación de PDF de etiquetas adhesivas y hoja de códigos (T7.4).

use pos_print::labels::layout::{
    get_available_layouts, layout_carta_30, paginate, summary, LabelItem,
};
use pos_print::labels::pdf::generate_labels_pdf;
use pos_print::labels::sheet::generate_code_sheet_pdf;

#[test]
fn cada_formato_de_etiqueta_cabe_en_su_hoja() {
    let layouts = get_available_layouts();
    assert_eq!(layouts.len(), 4);
    for l in layouts {
        assert!(l.fits(), "La plantilla {} no cabe en su hoja", l.name);
    }
}

#[test]
fn posicion_correcta_en_la_hoja_carta_30() {
    let carta = layout_carta_30();
    assert_eq!(carta.position(0), (4.8, 12.7));

    let (x, y) = carta.position(4); // Fila 1 (segunda fila), Columna 1 (segunda col)
    let expected_x = 4.8 + 66.7 + 3.2;
    let expected_y = 12.7 + 25.4;
    assert!((x - expected_x).abs() < 0.01);
    assert!((y - expected_y).abs() < 0.01);
}

#[test]
fn paginacion_y_resumen_de_etiquetas() {
    let items = vec![1, 2, 3, 4, 5];
    let pages = paginate(&items, 2);
    assert_eq!(pages.len(), 3);
    assert_eq!(pages[0], vec![1, 2]);
    assert_eq!(pages[2], vec![5]);

    let label_items = vec![
        LabelItem {
            code: "5507".to_string(),
            name: "Comal".to_string(),
            price_cents: 18000,
            is_qr: false,
        };
        31
    ];
    let sum_txt = summary(&label_items, Some(&layout_carta_30()));
    assert_eq!(sum_txt, "1 producto · 31 etiquetas · 2 hojas");
}

#[test]
fn generacion_de_pdf_de_30_etiquetas_valido() {
    let items: Vec<LabelItem> = (0..30)
        .map(|i| LabelItem {
            code: format!("20000000{:04}", i),
            name: format!("Producto {:02}", i),
            price_cents: (i as i64 + 1) * 1000,
            is_qr: i % 5 == 0,
        })
        .collect();

    let layout = layout_carta_30();
    let pdf_bytes = generate_labels_pdf(&items, &layout, true);

    assert!(!pdf_bytes.is_empty());
    // Todo PDF válido inicia con %PDF- y termina con %%EOF
    assert!(pdf_bytes.starts_with(b"%PDF-1.4"));
    let as_str = String::from_utf8_lossy(&pdf_bytes);
    assert!(as_str.contains("%%EOF"));
    assert!(as_str.contains("/Type /Catalog"));
    assert!(as_str.contains("/Type /Pages"));
    assert!(as_str.contains("Producto 00"));
}

#[test]
fn generacion_de_hoja_de_codigos_de_caja_en_pdf() {
    let items: Vec<LabelItem> = (0..15)
        .map(|i| LabelItem {
            code: format!("{:04}", 1000 + i),
            name: format!("Articulo sin codigo {}", i),
            price_cents: (i as i64 + 5) * 500,
            is_qr: false,
        })
        .collect();

    let pdf_bytes = generate_code_sheet_pdf(&items, "TIENDA DEMO");
    assert!(!pdf_bytes.is_empty());
    assert!(pdf_bytes.starts_with(b"%PDF-1.4"));
    let as_str = String::from_utf8_lossy(&pdf_bytes);
    assert!(as_str.contains("%%EOF"));
    assert!(as_str.contains("Hoja de c\\363digos"));
    assert!(as_str.contains("TIENDA DEMO"));
}
