//! Español en lo que se imprime: acentos y ñ llegan bien a la impresora térmica (PC850) y al PDF.

use pos_print::ticket::build_test_ticket_escpos;
use pos_print::{encoding::encode_text, CodePage, PaperWidth};

fn contiene(bytes: &[u8], aguja: &[u8]) -> bool {
    bytes.windows(aguja.len()).any(|w| w == aguja)
}

#[test]
fn el_ticket_de_prueba_lleva_los_acentos_en_pc850() {
    let opts = pos_print::ticket::PrintOptions {
        paper_width: PaperWidth::Width80mm,
        ..Default::default()
    };
    let bytes = build_test_ticket_escpos("Piñata y Café", &opts);
    // ñ = 0xA4, é = 0x82, ó = 0xA2 en PC850.
    assert!(contiene(
        &bytes,
        &encode_text("Piñata y Café", CodePage::Pc850)
    ));
    assert!(contiene(
        &bytes,
        &encode_text("Descripción", CodePage::Pc850)
    ));
    assert!(contiene(
        &bytes,
        &encode_text("Prueba de impresión", CodePage::Pc850)
    ));
    assert!(contiene(&bytes, &[0xA4]) && contiene(&bytes, &[0x82]) && contiene(&bytes, &[0xA2]));
}

#[test]
fn todas_las_vocales_acentuadas_y_la_enie_tienen_byte_propio_en_pc850() {
    let texto = "áéíóúÁÉÍÓÚñÑüÜ¿¡";
    let bytes = encode_text(texto, CodePage::Pc850);
    assert_eq!(bytes.len(), texto.chars().count());
    assert!(
        bytes.iter().all(|b| *b != b'?'),
        "alguna letra se perdió: {bytes:?}"
    );
}

// La hoja de códigos va en español con acentos y ñ ya codificados para el PDF (WinAnsi, octal)
#[test]
fn la_hoja_de_codigos_lleva_acentos_y_enie_en_el_pdf() {
    use pos_print::labels::layout::LabelItem;
    use pos_print::labels::sheet::generate_code_sheet_pdf;
    let items = vec![LabelItem {
        code: "1001".into(),
        name: "Piñata de José".into(),
        price_cents: 12_500,
        is_qr: false,
    }];
    let pdf = generate_code_sheet_pdf(&items, "Papelería López");
    let texto = String::from_utf8_lossy(&pdf);
    for esperado in [
        "Hoja de c\\363digos",
        "Escanee desde aqu\\355",
        "P\\341gina 1 de 1",
        "Pi\\361ata de Jos\\351",
        "Papeler\\355a L\\363pez",
        "C\\363digo 1001",
    ] {
        assert!(texto.contains(esperado), "falta {esperado:?} en el PDF");
    }
    assert!(!texto.contains("Pagina"), "quedó un texto sin acento");
}
