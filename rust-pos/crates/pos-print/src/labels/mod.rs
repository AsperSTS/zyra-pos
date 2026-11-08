//! Módulos de formato y generación de etiquetas adhesivas y hoja de códigos de caja.

pub mod layout;
pub mod pdf;
pub mod sheet;

pub use layout::{
    find_layout, get_available_layouts, layout_a4_65, layout_carta_30, layout_carta_48,
    layout_rollo_50x25, paginate, summary, GenerateLabelsInput, GeneratedPdfResult, LabelItem,
    LabelLayout,
};
pub use pdf::generate_labels_pdf;
pub use sheet::generate_code_sheet_pdf;
