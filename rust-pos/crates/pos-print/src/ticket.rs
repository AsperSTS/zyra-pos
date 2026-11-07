//! Ensamblado de tickets de venta en formato binario ESC/POS (T7.3).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::encoding::CodePage;
use crate::escpos::{Alignment, CutType, DrawerPin, EscPosBuilder, QrErrorCorrection, TextSize};
use crate::layout::{center_text, divider, three_columns, two_columns, PaperWidth};

/// Línea de producto dentro del ticket.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct ReceiptItem {
    pub name: String,
    pub qty: String,
    pub unit_price: Option<String>,
    pub promo_or_discount: Option<String>,
    pub subtotal: String,
}

/// Forma y monto de pago aplicado en la venta.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct ReceiptPayment {
    pub label: String,
    pub amount: String,
}

/// Datos completos para renderizar un comprobante de venta térmico.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct ReceiptData {
    pub store_name: String,
    pub subtitle: Option<String>,
    pub address: Option<String>,
    pub phone: Option<String>,
    pub folio: String,
    pub date_time: String,
    pub cashier: Option<String>,
    pub customer: Option<String>,
    pub items: Vec<ReceiptItem>,
    pub total: String,
    pub payments: Vec<ReceiptPayment>,
    pub received_amount: Option<String>,
    pub change_amount: Option<String>,
    pub footer_lines: Vec<String>,
    pub qr_payload: Option<String>,
    pub is_cancelled: bool,
}

/// Configuración de la impresora térmica en la tienda.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct PrinterSettings {
    pub enabled: bool,
    pub connection_type: String,
    pub ip: String,
    pub port: u16,
    pub paper_width: PaperWidth,
    pub open_drawer_on_sale: bool,
    pub auto_print_on_sale: bool,
}

impl Default for PrinterSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            connection_type: "none".to_string(),
            ip: "192.168.1.200".to_string(),
            port: 9100,
            paper_width: PaperWidth::Width58mm,
            open_drawer_on_sale: false,
            auto_print_on_sale: false,
        }
    }
}

/// Resultado de una operación de impresión o prueba física.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct PrinterResult {
    pub success: bool,
    pub message: String,
}

/// Opciones de renderizado e impresión del ticket.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct PrintOptions {
    pub paper_width: PaperWidth,
    pub open_drawer: bool,
    pub cut_paper: bool,
    pub print_qr: bool,
}

impl Default for PrintOptions {
    fn default() -> Self {
        Self {
            paper_width: PaperWidth::Width58mm,
            open_drawer: false,
            cut_paper: true,
            print_qr: true,
        }
    }
}

/// Renderiza el encabezado del ticket (nombre de negocio y datos generales).
fn render_header(b: &mut EscPosBuilder, data: &ReceiptData, width: usize) {
    b.align(Alignment::Center);
    b.bold(true).size(TextSize::DoubleHeight);
    b.line(&data.store_name);
    b.bold(false).size(TextSize::Normal);

    if let Some(sub) = &data.subtitle {
        b.line(sub);
    }
    if let Some(addr) = &data.address {
        b.line(addr);
    }
    if let Some(phone) = &data.phone {
        b.line(&format!("Tel: {}", phone));
    }
    b.line(&divider('-', width));
}

/// Renderiza los metadatos de la venta: folio, fecha, cajero y cliente.
fn render_metadata(b: &mut EscPosBuilder, data: &ReceiptData, width: usize) {
    b.align(Alignment::Left);
    if data.is_cancelled {
        b.align(Alignment::Center).invert(true).bold(true);
        b.line(&center_text("*** TICKET CANCELADO ***", width));
        b.invert(false).bold(false).align(Alignment::Left);
    }

    b.line(&two_columns("Folio:", &data.folio, width));
    b.line(&two_columns("Fecha:", &data.date_time, width));
    if let Some(cashier) = &data.cashier {
        b.line(&two_columns("Atendio:", cashier, width));
    }
    if let Some(cust) = &data.customer {
        b.line(&two_columns("Cliente:", cust, width));
    }
    b.line(&divider('-', width));
}

/// Renderiza la lista de artículos y sus promociones.
fn render_items(b: &mut EscPosBuilder, items: &[ReceiptItem], width: usize) {
    b.align(Alignment::Left);
    let header_lines = three_columns("Cant", "Descripcion", "Importe", width);
    for hl in header_lines {
        b.line(&hl);
    }
    b.line(&divider('-', width));

    for item in items {
        let lines = three_columns(&item.qty, &item.name, &item.subtotal, width);
        for line in lines {
            b.line(&line);
        }
        if let Some(promo) = &item.promo_or_discount {
            b.line(&format!("  * Promocion: {}", promo));
        }
    }
    b.line(&divider('-', width));
}

/// Renderiza los totales y formas de pago.
fn render_totals(b: &mut EscPosBuilder, data: &ReceiptData, width: usize) {
    b.align(Alignment::Left);
    b.bold(true);
    b.line(&two_columns("TOTAL:", &data.total, width));
    b.bold(false);

    for p in &data.payments {
        b.line(&two_columns(
            &format!("Pago ({}):", p.label),
            &p.amount,
            width,
        ));
    }
    if let Some(rec) = &data.received_amount {
        b.line(&two_columns("Recibido:", rec, width));
    }
    if let Some(chg) = &data.change_amount {
        b.line(&two_columns("Cambio:", chg, width));
    }
    b.line(&divider('-', width));
}

/// Renderiza el pie de ticket, agradecimiento y código QR del folio.
fn render_footer(b: &mut EscPosBuilder, data: &ReceiptData, opts: &PrintOptions, _width: usize) {
    b.align(Alignment::Center);
    for line in &data.footer_lines {
        b.line(line);
    }

    if opts.print_qr {
        if let Some(qr_text) = &data.qr_payload {
            let mod_size = match opts.paper_width {
                PaperWidth::Width58mm => 4,
                PaperWidth::Width80mm => 6,
            };
            b.feed(1);
            b.qr_code(qr_text, mod_size, QrErrorCorrection::M);
            b.line(&data.folio);
        }
    }
    b.feed(2);
    if opts.cut_paper {
        b.cut(CutType::Partial);
    }
}

/// Construye la secuencia completa de bytes ESC/POS para el ticket de venta.
pub fn build_receipt_escpos(data: &ReceiptData, opts: &PrintOptions) -> Vec<u8> {
    let mut builder = EscPosBuilder::new(CodePage::Pc850);
    let width = opts.paper_width.columns();

    if opts.open_drawer {
        builder.open_drawer(DrawerPin::Pin2);
    }

    render_header(&mut builder, data, width);
    render_metadata(&mut builder, data, width);
    render_items(&mut builder, &data.items, width);
    render_totals(&mut builder, data, width);
    render_footer(&mut builder, data, opts, width);

    builder.build()
}

/// Genera solo el pulso binario para abrir el cajón de dinero.
pub fn build_open_drawer_escpos() -> Vec<u8> {
    let mut builder = EscPosBuilder::new(CodePage::Pc850);
    builder.open_drawer(DrawerPin::Pin2);
    builder.build()
}

/// Genera un ticket de prueba para verificar conectividad y ancho de papel.
pub fn build_test_ticket_escpos(store_name: &str, opts: &PrintOptions) -> Vec<u8> {
    let test_data = ReceiptData {
        store_name: store_name.to_string(),
        subtitle: Some("Prueba de impresion ESC/POS".to_string()),
        address: None,
        phone: None,
        folio: "TEST-0001".to_string(),
        date_time: "2026-11-07 00:00".to_string(),
        cashier: Some("Administrador".to_string()),
        customer: None,
        items: vec![
            ReceiptItem {
                name: "Articulo de prueba A".to_string(),
                qty: "1.0".to_string(),
                unit_price: Some("$10.00".to_string()),
                promo_or_discount: None,
                subtotal: "$10.00".to_string(),
            },
            ReceiptItem {
                name: "Articulo con nombre largo para verificar salto de linea".to_string(),
                qty: "2.0".to_string(),
                unit_price: Some("$15.00".to_string()),
                promo_or_discount: Some("2x1".to_string()),
                subtotal: "$15.00".to_string(),
            },
        ],
        total: "$25.00".to_string(),
        payments: vec![ReceiptPayment {
            label: "Efectivo".to_string(),
            amount: "$50.00".to_string(),
        }],
        received_amount: Some("$50.00".to_string()),
        change_amount: Some("$25.00".to_string()),
        footer_lines: vec![
            "Impresora configurada correctamente".to_string(),
            "Zyra POS".to_string(),
        ],
        qr_payload: Some("TEST-0001".to_string()),
        is_cancelled: false,
    };

    build_receipt_escpos(&test_data, opts)
}
