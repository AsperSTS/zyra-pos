//! Cargas útiles (payloads) fuertemente tipadas para eventos de Zyra v2.
//!
//! Reglas de serialización:
//! - NUNCA usar `deny_unknown_fields` para permitir evolución hacia adelante sin romper réplicas.
//! - Dinero siempre en `Cents`.
//! - Cantidades siempre en `Milli`.

use serde::{Deserialize, Serialize};

use crate::money::{Cents, Milli};

// ==========================================
// 1. Usuarios y Sesión (P)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserCreatedPayload {
    pub user_id: String,
    pub name: String,
    pub username: String,
    pub role: String,
    pub pin_hash: String,
    pub active: bool,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserUpdatedPayload {
    pub user_id: String,
    pub name: Option<String>,
    pub username: Option<String>,
    pub role: Option<String>,
    pub active: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserPinChangedPayload {
    pub user_id: String,
    pub pin_hash: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserDeactivatedPayload {
    pub user_id: String,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthSessionStartedPayload {
    pub session_id: String,
    pub user_id: String,
    pub device_id: String,
    pub started_at: i64,
    /// Cómo entró: `pin` o `sensor` (R59, R64).
    pub method: String,
}

// ==========================================
// 2. Dispositivos (P)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceRevokedPayload {
    pub device_id: String,
    pub revoked_by: String,
    pub reason: String,
    pub revoked_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceQuarantineResolvedPayload {
    pub quarantine_id: String,
    pub action: String,
    pub resolution_note: Option<String>,
}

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

// ==========================================
// 5. Stock e Inventario (P)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StockReceivedPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub move_id: Option<String>,
    pub product_id: String,
    pub qty_milli: Milli,
    pub unit_cost_cents: Option<Cents>,
    pub supplier: Option<String>,
    pub reference: Option<String>,
    pub note: Option<String>,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StockAdjustedPayload {
    pub move_id: String,
    pub product_id: String,
    pub delta_milli: Milli,
    pub reason: String,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StockCountedPayload {
    pub move_id: String,
    pub product_id: String,
    pub counted_milli: Milli,
    pub previous_milli: Milli,
    pub reason: String,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StockLossPayload {
    pub move_id: String,
    pub product_id: String,
    pub qty_milli: Milli,
    pub reason: String,
    pub note: Option<String>,
}

// ==========================================
// 6. Ventas (P)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalePaymentPayload {
    pub method: String,
    pub amount: Cents,
    pub reference: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaleItemPayload {
    pub item_id: String,
    pub product_id: Option<String>,
    pub code: String,
    pub name: String,
    pub unit: String,
    pub qty: Milli,
    pub list_price: Cents,
    pub unit_price: Cents,
    pub unit_cost: Option<Cents>,
    pub discount: Cents,
    pub subtotal: Cents,
    pub price_override_reason: Option<String>,
    pub promo_id: Option<String>,
    pub tax_rate_bp: Option<i64>,
}

/// Forma canónica de `sale.completed` (la que emite `ops` y lee la proyección).
/// `sale` es el objeto de cabecera de la venta; `items` y `payments` van como objetos JSON.
/// Las formas planas de versiones anteriores las lleva el upcaster (`events/upcast.rs`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaleCompletedPayload {
    pub sale: serde_json::Value,
    #[serde(default)]
    pub items: Vec<serde_json::Value>,
    #[serde(default)]
    pub payments: Vec<serde_json::Value>,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaleCancelledPayload {
    pub sale_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cancel_id: Option<String>,
    pub reason: String,
    #[serde(default = "default_true")]
    pub restored_stock: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaleRefundLinePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sale_item_id: Option<String>,
    pub product_id: Option<String>,
    pub qty_milli: Milli,
    pub amount_cents: Cents,
    pub restocked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaleRefundedPayload {
    pub sale_id: String,
    pub refund_id: String,
    pub amount_cents: Cents,
    pub lines: Vec<SaleRefundLinePayload>,
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit_cents: Option<Cents>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cash_cents: Option<Cents>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason_code: Option<String>,
}

// ==========================================
// 7. Clientes y Crédito (P)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomerUpsertedPayload {
    pub customer_id: String,
    pub name: String,
    pub phone: Option<String>,
    pub credit_limit_cents: Cents,
    pub has_credit: bool,
    pub tax_id: Option<String>,
    pub tax_name: Option<String>,
    pub tax_zip: Option<String>,
    pub tax_regime: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaymentReceivedPayload {
    pub id: String,
    pub customer_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sale_id: Option<String>,
    pub amount_cents: Cents,
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cash_session_id: Option<String>,
    pub note: String,
    pub created_at: i64,
    pub device_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoanGrantedPayload {
    pub id: String,
    pub customer_id: String,
    pub amount_cents: Cents,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_at: Option<i64>,
    pub note: String,
    pub from_cash: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cash_session_id: Option<String>,
    pub created_at: i64,
    pub device_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoanPaymentPayload {
    pub id: String,
    pub loan_id: String,
    pub amount_cents: Cents,
    pub method: String,
    pub note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cash_session_id: Option<String>,
    pub created_at: i64,
    pub device_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreditOpenedPayload {
    pub credit_id: String,
    pub customer_id: String,
    pub sale_id: Option<String>,
    /// `flexible`, `plazos` o `prestamo` (R41–R46).
    pub term_type: String,
    pub principal_cents: Cents,
    pub down_payment_cents: Cents,
    pub installments_count: u32,
    pub frequency: String,
    pub item_description: String,
    pub notes: String,
    pub installments: Vec<CreditInstallmentPayload>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreditInstallmentPayload {
    pub installment_num: i64,
    pub due_date: i64,
    pub amount_cents: Cents,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreditPaymentPayload {
    pub payment_id: String,
    pub credit_id: String,
    pub customer_id: String,
    pub amount_cents: Cents,
    pub cash_session_id: Option<String>,
    pub method: String,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreditAdjustedPayload {
    pub adjustment_id: String,
    pub credit_id: String,
    pub customer_id: String,
    pub delta_cents: Cents,
    pub reason: String,
}

// ==========================================
// 8. Caja y Gastos (P)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CashOpenedPayload {
    pub session_id: String,
    pub cashier_id: String,
    pub initial_cents: Cents,
    pub opened_at: i64,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CashClosedPayload {
    pub session_id: String,
    pub closed_by: String,
    pub closed_at: i64,
    /// `None` = cierre sin conteo (R38).
    pub declared_cents: Option<Cents>,
    pub expected_cents: Cents,
    pub difference_cents: Cents,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CashMovedPayload {
    pub move_id: String,
    pub session_id: String,
    pub kind: String, // "in", "out", "drop"
    pub amount_cents: Cents,
    pub reason: String,
    pub authorized_by: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpenseRecordedPayload {
    pub expense_id: String,
    pub session_id: Option<String>,
    pub category: String,
    pub amount_cents: Cents,
    pub description: String,
    pub recipient: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpenseVoidedPayload {
    pub expense_id: String,
    pub reason: String,
    pub voided_by: String,
    /// Rastro de auditoría: lo que se anuló, tal como estaba.
    pub description: String,
    pub amount_cents: Cents,
    pub category: String,
}

// ==========================================
// 9. Configuración (P)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsUpdatedPayload {
    pub key: String,
    pub value: serde_json::Value,
}

// ==========================================
// 10. Reversiones (D)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevertAppliedPayload {
    pub revert_id: String,
    pub target_event_id: String,
    pub compensation_event_ids: Vec<String>,
    /// Eventos que esta reversión deshace (R63). Campo agregado en T7.6.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reverted_event_ids: Vec<String>,
    pub reason: String,
}

// ==========================================
// 11. Pedidos y Encargos (D)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderItemPayload {
    pub item_id: String,
    pub product_id: Option<String>,
    pub name: String,
    pub qty: Milli,
    pub unit_price: Cents,
    pub subtotal: Cents,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderCreatedPayload {
    pub order_id: String,
    pub kind: String, // "layaway" o "special_order"
    pub customer_id: String,
    pub total_cents: Cents,
    pub deposit_cents: Cents,
    pub due_date: Option<i64>,
    pub items: Vec<OrderItemPayload>,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderDepositAddedPayload {
    pub order_id: String,
    pub deposit_id: String,
    pub amount_cents: Cents,
    pub method: String,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderReadyPayload {
    pub order_id: String,
    pub ready_at: i64,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderDeliveredPayload {
    pub order_id: String,
    pub delivered_at: i64,
    pub sale_id: Option<String>,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderCancelledPayload {
    pub order_id: String,
    pub cancelled_at: i64,
    pub reason: String,
    pub refund_amount_cents: Cents,
}

// ==========================================
// 12. Promociones (D)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromoCreatedPayload {
    pub promo_id: String,
    pub name: String,
    pub kind: String,
    pub rule_payload: serde_json::Value,
    pub start_at: Option<i64>,
    pub end_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromoUpdatedPayload {
    pub promo_id: String,
    pub fields: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromoEndedPayload {
    pub promo_id: String,
    pub ended_at: i64,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomerPriceSetPayload {
    pub customer_id: String,
    pub product_id: String,
    pub special_price_cents: Cents,
}

// ==========================================
// 13. Licencia (D)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenseInstalledPayload {
    pub license_key: String,
    pub plan: String,
    pub valid_until: i64,
    pub signature: String,
}

/// Valida en desarrollo que cualquier carga útil emitida cumpla con su struct tipado canónico.
pub fn validate_event_schema(
    kind: &str,
    raw_payload: &serde_json::Value,
) -> crate::error::Result<()> {
    use crate::error::CoreError;
    let upcasted = crate::events::upcast::upcast(kind, 1, raw_payload.clone());
    let payload = &upcasted;
    match kind {
        "user.created" => {
            serde_json::from_value::<UserCreatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "user.updated" => {
            serde_json::from_value::<UserUpdatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "user.pin_changed" => {
            serde_json::from_value::<UserPinChangedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "user.deactivated" => {
            serde_json::from_value::<UserDeactivatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "auth.session_started" => {
            serde_json::from_value::<AuthSessionStartedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "device.revoked" => {
            serde_json::from_value::<DeviceRevokedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "device.quarantine_resolved" => {
            serde_json::from_value::<DeviceQuarantineResolvedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "product.created" => {
            serde_json::from_value::<ProductCreatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "product.updated" => {
            serde_json::from_value::<ProductUpdatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "product.barcode_added" => {
            serde_json::from_value::<ProductBarcodeAddedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "product.barcode_removed" => {
            serde_json::from_value::<ProductBarcodeRemovedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "category.created" => {
            serde_json::from_value::<CategoryCreatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "unit.created" => {
            serde_json::from_value::<UnitCreatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "code_conflict.resolved" => {
            serde_json::from_value::<CodeConflictResolvedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "price.changed" => {
            serde_json::from_value::<PriceChangedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "price.scheduled" => {
            serde_json::from_value::<PriceScheduledPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "price.schedule_cancelled" => {
            serde_json::from_value::<PriceScheduleCancelledPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "stock.received" => {
            serde_json::from_value::<StockReceivedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "stock.adjusted" => {
            serde_json::from_value::<StockAdjustedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "stock.counted" => {
            serde_json::from_value::<StockCountedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "stock.loss" => {
            serde_json::from_value::<StockLossPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "sale.completed" => {
            serde_json::from_value::<SaleCompletedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "sale.cancelled" => {
            serde_json::from_value::<SaleCancelledPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "sale.refunded" => {
            serde_json::from_value::<SaleRefundedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "customer.upserted" | "customer.upsert" => {
            serde_json::from_value::<CustomerUpsertedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "credit.opened" => {
            serde_json::from_value::<CreditOpenedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "credit.payment" => {
            serde_json::from_value::<CreditPaymentPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "credit.adjusted" => {
            serde_json::from_value::<CreditAdjustedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "cash.opened" => {
            serde_json::from_value::<CashOpenedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "cash.closed" => {
            serde_json::from_value::<CashClosedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "cash.moved" => {
            serde_json::from_value::<CashMovedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "expense.recorded" => {
            serde_json::from_value::<ExpenseRecordedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "expense.voided" => {
            serde_json::from_value::<ExpenseVoidedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "settings.updated" => {
            serde_json::from_value::<SettingsUpdatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "revert.applied" => {
            serde_json::from_value::<RevertAppliedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "order.created" => {
            serde_json::from_value::<OrderCreatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "order.deposit_added" => {
            serde_json::from_value::<OrderDepositAddedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "order.ready" => {
            serde_json::from_value::<OrderReadyPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "order.delivered" => {
            serde_json::from_value::<OrderDeliveredPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "order.cancelled" => {
            serde_json::from_value::<OrderCancelledPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "promo.created" => {
            serde_json::from_value::<PromoCreatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "promo.updated" => {
            serde_json::from_value::<PromoUpdatedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "promo.ended" => {
            serde_json::from_value::<PromoEndedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "customer.price_set" => {
            serde_json::from_value::<CustomerPriceSetPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "license.installed" => {
            serde_json::from_value::<LicenseInstalledPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "product.upsert" => {
            serde_json::from_value::<ProductUpsertPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "loan.granted" => {
            serde_json::from_value::<LoanGrantedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "loan.payment" => {
            serde_json::from_value::<LoanPaymentPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        "payment.received" => {
            serde_json::from_value::<PaymentReceivedPayload>(payload.clone())
                .map_err(|e| CoreError::msg(format!("Esquema inválido para {kind}: {e}")))?;
        }
        _ => {}
    }
    Ok(())
}
