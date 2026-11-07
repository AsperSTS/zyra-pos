//! Pruebas exhaustivas del generador de comandos ESC/POS (T7.3).

use pos_print::encoding::{encode_text, CodePage};
use pos_print::escpos::{Alignment, CutType, EscPosBuilder, QrErrorCorrection, TextSize};
use pos_print::layout::{divider, three_columns, two_columns, PaperWidth};
use pos_print::ticket::{
    build_open_drawer_escpos, build_receipt_escpos, build_test_ticket_escpos, PrintOptions,
    ReceiptData, ReceiptItem, ReceiptPayment,
};

#[test]
fn inicializacion_y_comandos_esc_pos_basicos() {
    let mut b = EscPosBuilder::new(CodePage::Pc850);
    b.align(Alignment::Center)
        .bold(true)
        .size(TextSize::DoubleBoth)
        .line("HOLA")
        .bold(false)
        .feed(2)
        .cut(CutType::Partial);

    let bytes = b.build();

    // Init: 1B 40
    assert_eq!(&bytes[0..2], &[0x1B, 0x40]);
    // CodePage PC850: 1B 74 02
    assert_eq!(&bytes[2..5], &[0x1B, 0x74, 0x02]);
    // Align Center: 1B 61 01
    assert!(bytes.windows(3).any(|w| w == [0x1B, 0x61, 0x01]));
    // Bold On: 1B 45 01
    assert!(bytes.windows(3).any(|w| w == [0x1B, 0x45, 0x01]));
    // Double Both: 1D 21 11
    assert!(bytes.windows(3).any(|w| w == [0x1D, 0x21, 0x11]));
    // Feed 2: 1B 64 02
    assert!(bytes.windows(3).any(|w| w == [0x1B, 0x64, 0x02]));
    // Cut Partial: 1D 56 41 03
    assert!(bytes.windows(4).any(|w| w == [0x1D, 0x56, 0x41, 0x03]));
}

#[test]
fn codificacion_caracteres_en_espanol() {
    // á -> 0xA0, é -> 0x82, í -> 0xA1, ó -> 0xA2, ú -> 0xA3, ñ -> 0xA4, Ñ -> 0xA5
    let text = "Niño café azúcar";
    let encoded = encode_text(text, CodePage::Pc850);

    // 'N', 'i', 'ñ' (0xA4), 'o', ' ', 'c', 'a', 'f', 'é' (0x82)...
    assert_eq!(encoded[2], 0xA4);
    assert_eq!(encoded[8], 0x82);
    assert_eq!(encoded[12], 0xA3);

    // En ASCII limpio los acentos se normalizan sin romper
    let ascii = encode_text(text, CodePage::Ascii);
    assert_eq!(
        std::str::from_utf8(&ascii).unwrap_or(""),
        "Nino cafe azucar"
    );
}

#[test]
fn formato_de_columnas_para_58mm_y_80mm() {
    // 58 mm: 32 columnas
    let row_58 = two_columns("Subtotal:", "$120.00", 32);
    assert_eq!(row_58.chars().count(), 32);
    assert!(row_58.starts_with("Subtotal:"));
    assert!(row_58.ends_with("$120.00"));

    // 80 mm: 48 columnas
    let row_80 = two_columns("TOTAL A PAGAR:", "$1,250.50", 48);
    assert_eq!(row_80.chars().count(), 48);
    assert!(row_80.starts_with("TOTAL A PAGAR:"));
    assert!(row_80.ends_with("$1,250.50"));

    // Divisores de ancho exacto
    assert_eq!(divider('-', 32).len(), 32);
    assert_eq!(divider('=', 48).len(), 48);
}

#[test]
fn tres_columnas_ajusta_texto_largo_con_salto_de_linea() {
    let lines = three_columns(
        "1.0",
        "Blusa de encaje con mangas largas bordadas color beige",
        "$350.00",
        32,
    );

    // Debe generar múltiples líneas debido a que la descripción supera 32 - (5 + 9) = 18 caracteres
    assert!(lines.len() >= 3);
    // La primera línea contiene la cantidad y el importe alineados a los extremos
    assert!(lines[0].starts_with("1.0  "));
    assert!(lines[0].ends_with("$350.00"));
    // Todas las líneas respetan un ancho máximo de 32 caracteres
    for line in &lines {
        assert!(line.chars().count() <= 32);
    }
}

#[test]
fn pulso_de_apertura_de_cajon_de_dinero() {
    let bytes = build_open_drawer_escpos();
    // Comando ESC p m t1 t2: 1B 70 00 19 FA
    assert_eq!(
        bytes,
        &[0x1B, 0x40, 0x1B, 0x74, 0x02, 0x1B, 0x70, 0x00, 25, 250]
    );
}

#[test]
fn generacion_de_codigo_qr_nativo_esc_pos() {
    let mut b = EscPosBuilder::new(CodePage::Pc850);
    b.qr_code("FOLIO-2026-0001", 4, QrErrorCorrection::M);
    let bytes = b.build();

    // Modelo 2: 1D 28 6B 04 00 31 41 32 00
    assert!(bytes
        .windows(9)
        .any(|w| w == [0x1D, 0x28, 0x6B, 0x04, 0x00, 0x31, 0x41, 0x32, 0x00]));
    // Tamaño 4: 1D 28 6B 03 00 31 43 04
    assert!(bytes
        .windows(8)
        .any(|w| w == [0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x43, 0x04]));
    // Nivel M (49): 1D 28 6B 03 00 31 45 31
    assert!(bytes
        .windows(8)
        .any(|w| w == [0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x45, 49]));
    // Imprimir símbolo: 1D 28 6B 03 00 31 51 30
    assert!(bytes
        .windows(8)
        .any(|w| w == [0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x51, 0x30]));
}

#[test]
fn construccion_completa_ticket_de_venta_con_promocion_y_qr() {
    let receipt = ReceiptData {
        store_name: "TIENDA DEMO".to_string(),
        subtitle: Some("Ropa y Calzado".to_string()),
        address: Some("Av. Principal #123".to_string()),
        phone: Some("3312345678".to_string()),
        folio: "VENTA-0042".to_string(),
        date_time: "2026-11-07 14:30".to_string(),
        cashier: Some("Maria".to_string()),
        customer: Some("Maria Lopez".to_string()),
        items: vec![
            ReceiptItem {
                name: "Playera estampada".to_string(),
                qty: "2.0".to_string(),
                unit_price: Some("$100.00".to_string()),
                promo_or_discount: Some("2x1".to_string()),
                subtotal: "$100.00".to_string(),
            },
            ReceiptItem {
                name: "Calcetines pack 3".to_string(),
                qty: "1.0".to_string(),
                unit_price: Some("$45.00".to_string()),
                promo_or_discount: None,
                subtotal: "$45.00".to_string(),
            },
        ],
        total: "$145.00".to_string(),
        payments: vec![
            ReceiptPayment {
                label: "Efectivo".to_string(),
                amount: "$100.00".to_string(),
            },
            ReceiptPayment {
                label: "Tarjeta".to_string(),
                amount: "$45.00".to_string(),
            },
        ],
        received_amount: Some("$100.00".to_string()),
        change_amount: Some("$0.00".to_string()),
        footer_lines: vec!["Gracias por su preferencia".to_string()],
        qr_payload: Some("VENTA-0042".to_string()),
        is_cancelled: false,
    };

    let opts = PrintOptions {
        paper_width: PaperWidth::Width58mm,
        open_drawer: true,
        cut_paper: true,
        print_qr: true,
    };

    let bytes = build_receipt_escpos(&receipt, &opts);
    assert!(!bytes.is_empty());
    // Abre cajón
    assert!(bytes.windows(5).any(|w| w == [0x1B, 0x70, 0x00, 25, 250]));
    // Contiene nombre del negocio
    let as_lossy = String::from_utf8_lossy(&bytes);
    assert!(as_lossy.contains("TIENDA DEMO"));
    assert!(as_lossy.contains("VENTA-0042"));
    assert!(as_lossy.contains("2x1"));
    // Contiene corte
    assert!(bytes.windows(4).any(|w| w == [0x1D, 0x56, 0x41, 0x03]));
}

#[test]
fn ticket_cancelado_incluye_aviso_destacado() {
    let receipt = ReceiptData {
        store_name: "TIENDA DEMO".to_string(),
        subtitle: None,
        address: None,
        phone: None,
        folio: "VENTA-0099".to_string(),
        date_time: "2026-11-07 10:00".to_string(),
        cashier: None,
        customer: None,
        items: vec![],
        total: "$0.00".to_string(),
        payments: vec![],
        received_amount: None,
        change_amount: None,
        footer_lines: vec![],
        qr_payload: None,
        is_cancelled: true,
    };

    let opts = PrintOptions {
        paper_width: PaperWidth::Width80mm,
        open_drawer: false,
        cut_paper: true,
        print_qr: false,
    };

    let bytes = build_receipt_escpos(&receipt, &opts);
    let as_lossy = String::from_utf8_lossy(&bytes);
    assert!(as_lossy.contains("TICKET CANCELADO"));
}

#[test]
fn ticket_de_prueba_genera_bytes_validos_58mm_y_80mm() {
    let opts_58 = PrintOptions {
        paper_width: PaperWidth::Width58mm,
        open_drawer: false,
        cut_paper: true,
        print_qr: true,
    };
    let bytes_58 = build_test_ticket_escpos("Mi Tienda 58mm", &opts_58);
    assert!(!bytes_58.is_empty());

    let opts_80 = PrintOptions {
        paper_width: PaperWidth::Width80mm,
        open_drawer: true,
        cut_paper: true,
        print_qr: true,
    };
    let bytes_80 = build_test_ticket_escpos("Mi Tienda 80mm", &opts_80);
    assert!(!bytes_80.is_empty());
    assert!(bytes_80
        .windows(5)
        .any(|w| w == [0x1B, 0x70, 0x00, 25, 250]));
}
