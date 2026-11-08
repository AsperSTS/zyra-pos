//! `pos-print`: Generador puro de comandos ESC/POS para tickets térmicos (T7.3).
//!
//! Este crate es completamente puro: sin red, sin archivos, sin `unsafe` y sin
//! efectos secundarios. Su responsabilidad es ensamblar bytes estándar ESC/POS
//! listos para enviarse a impresoras térmicas de 58 mm y 80 mm por red, USB o Bluetooth.

#![forbid(unsafe_code)]

pub mod barcode;
pub mod encoding;
pub mod escpos;
pub mod labels;
pub mod layout;
pub mod ticket;

pub use barcode::{code128, ean13};
pub use encoding::CodePage;
pub use escpos::{Alignment, CutType, DrawerPin, EscPosBuilder, QrErrorCorrection, TextSize};
pub use labels::{
    find_layout, generate_code_sheet_pdf, generate_labels_pdf, get_available_layouts, layout_a4_65,
    layout_carta_30, layout_carta_48, layout_rollo_50x25, paginate, summary, GenerateLabelsInput,
    GeneratedPdfResult, LabelItem, LabelLayout,
};
pub use layout::PaperWidth;
pub use ticket::{
    build_open_drawer_escpos, build_receipt_escpos, build_test_ticket_escpos, PrintOptions,
    PrinterResult, PrinterSettings, ReceiptData, ReceiptItem, ReceiptPayment,
};
