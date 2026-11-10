//! Catálogo, artículos y precios (P).

use serde::{Deserialize, Serialize};

use crate::money::{Cents, Milli};

// ==========================================
// 3. Catálogo y Artículos (P)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductCreatedPayload {
    pub product_id: String,
    pub barcode: String,
    pub internal_code: Option<String>,
    pub name: String,
    pub search_name: String,
    pub category: String,
    pub unit: String,
    pub price_cents: Cents,
    pub cost_cents: Option<Cents>,
    pub stock_min_milli: Option<Milli>,
    pub active: bool,
    pub sat_key: Option<String>,
    pub sat_unit: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductUpdatedFields {
    pub barcode: Option<String>,
    pub internal_code: Option<String>,
    pub name: Option<String>,
    pub search_name: Option<String>,
    pub category: Option<String>,
    pub unit: Option<String>,
    pub price_cents: Option<Cents>,
    pub cost_cents: Option<Cents>,
    pub stock_min_milli: Option<Milli>,
    pub active: Option<bool>,
    pub sat_key: Option<String>,
    pub sat_unit: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductUpdatedPayload {
    pub product_id: String,
    pub fields: ProductUpdatedFields,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductBarcodeAddedPayload {
    pub product_id: String,
    pub barcode: String,
    pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductBarcodeRemovedPayload {
    pub product_id: String,
    pub barcode: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategoryCreatedPayload {
    pub category_id: String,
    pub name: String,
    pub parent_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitCreatedPayload {
    pub unit_id: String,
    pub name: String,
    pub symbol: String,
    pub allow_fractional: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeConflictResolvedPayload {
    pub conflict_id: String,
    pub barcode: String,
    #[serde(alias = "winning_product_id")]
    pub chosen_product_id: String,
    pub resolved_by: String,
    pub reassigned_code: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductBarcodeItemPayload {
    pub barcode: String,
    pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductUpsertProductPayload {
    pub id: String,
    pub barcode: String,
    pub internal_code: Option<String>,
    pub name: String,
    pub search_name: String,
    pub category: String,
    pub price_cents: Cents,
    pub cost_cents: Option<Cents>,
    pub unit: String,
    pub stock_min_milli: Milli,
    pub active: bool,
    pub sat_key: Option<String>,
    pub sat_unit: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductUpsertPayload {
    pub product: ProductUpsertProductPayload,
    pub barcodes: Vec<ProductBarcodeItemPayload>,
}

// ==========================================
// 4. Precios (P)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriceChangedPayload {
    pub product_id: String,
    pub price_cents: Cents,
    pub old_price_cents: Cents,
    pub strategy: String, // "ALL" o "KEEP"
    pub reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriceScheduledPayload {
    pub schedule_id: String,
    pub product_id: String,
    pub scheduled_price_cents: Cents,
    pub effective_at: i64,
    pub threshold_stock_milli: Milli,
    pub apply_mode: String, // "NEW_ONLY"
    pub reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriceScheduleCancelledPayload {
    pub product_id: String,
    pub schedule_id: Option<String>,
    pub reason: Option<String>,
}
