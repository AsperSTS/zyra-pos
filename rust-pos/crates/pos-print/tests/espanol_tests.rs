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
