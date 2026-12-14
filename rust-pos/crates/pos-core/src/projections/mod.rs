//! Proyecciones del almacén de eventos a tablas SQLite.
//!
//! Todas las proyecciones son conmutativas e idempotentes.

pub mod cash;
pub mod catalog;
pub mod credit;
pub mod customers;
pub mod orders;
pub mod promotions;
pub mod sales;
pub mod stock;
pub mod users;

use rusqlite::Connection;

use crate::error::Result;
use crate::model::Event;

/// Lista canónica de todas las tablas derivadas del log de eventos.
/// Usada por `Store::rebuild` para vaciar el estado y por `Store::state_hash` para auditar convergencia.
pub const PROJECTION_TABLES: &[&str] = &[
    "cash_closes",
    "cash_moves",
    "cash_sessions",
    "credit_adjustments",
    "credit_installments",
    "credit_payments",
    "credits",
    "customer_special_prices",
    "customers",
    "device_revocations",
    "expenses",
    "loan_payments",
    "loans",
    "order_cancellations",
    "order_deliveries",
    "order_deposits",
    "order_items",
    "order_ready",
    "orders",
    "payments",
    "price_changes",
    "price_schedules",
    "product_barcodes",
    "product_fields_hlc",
    "products",
    "promotion_deletes",
    "promotion_ends",
    "promotion_products",
    "promotion_updates",
    "promotions",
    "quarantine",
    "sale_cancellations",
    "sale_items",
    "sale_payments",
    "sale_refund_lines",
    "sale_refunds",
    "sales",
    "sessions_log",
    "settings",
    "stock_moves",
    "units",
    "users",
];

/// Tablas de hechos inmutables creadas para conmutatividad estricta (TS.2, B26).
/// Se borran al reconstruir proyecciones y se auditan para convergencia.
pub const COMMUTATIVE_FACT_TABLES: &[&str] = &[
    "barcode_removals",
    "code_conflict_resolutions",
    "expense_voids",
    "price_schedule_cancellations",
    "promotion_deletes",
    "quarantine_resolutions",
    "session_ends",
    "user_fields_hlc",
];

/// Aplica un evento a las tablas de proyección de SQLite según su `kind`.
pub fn apply(conn: &Connection, event: &Event) -> Result<()> {
    // Forma canónica antes de proyectar: el upcaster nunca toca el evento guardado (paso 2 de AUD4).
    let canonico = Event {
        payload: crate::events::upcast::upcast(
            &event.kind,
            event.schema_ver,
            event.payload.clone(),
        ),
        ..event.clone()
    };
    apply_canonico(conn, &canonico)
}

fn apply_catalogo_ventas(conn: &Connection, event: &Event) -> Option<Result<()>> {
    Some(match event.kind.as_str() {
        // Catálogo y códigos
        "product.created" => catalog::apply_product_created(conn, event),
        "product.updated" => catalog::apply_product_updated(conn, event),
        "product.barcode_added" | "product.barcode.add" => {
            catalog::apply_barcode_added(conn, event)
        }
        "product.barcode_removed" => catalog::apply_barcode_removed(conn, event),
        "product.upsert" => catalog::apply_legacy_product_upsert(conn, event),
        "code_conflict.resolved" => catalog::apply_code_conflict_resolved(conn, event),
        "unit.created" => catalog::apply_unit_created(conn, event),
        // Inventario y precios (R13, R14, R17)
        "stock.received" | "stock.adjusted" | "stock.counted" | "stock.loss" => {
            stock::apply_stock_move(conn, event)
        }
        "price.changed" => stock::apply_price_changed(conn, event),
        "price.scheduled" => stock::apply_price_scheduled(conn, event),
        "price.schedule_cancelled" => stock::apply_price_schedule_cancelled(conn, event),
        // Ventas
        "sale.completed" => sales::apply_sale_completed(conn, event),
        "sale.cancelled" => sales::apply_sale_cancelled(conn, event),
        "sale.refunded" => sales::apply_sale_refunded(conn, event),
        // Clientes
        "customer.upserted" | "customer.upsert" => customers::apply_customer_upsert(conn, event),
        _ => return None,
    })
}

fn apply_creditos_caja(conn: &Connection, event: &Event) -> Option<Result<()>> {
    Some(match event.kind.as_str() {
        // Crédito y préstamos
        "credit.opened" => credit::apply_credit_opened(conn, event),
        "credit.payment" => credit::apply_credit_payment(conn, event),
        "credit.adjusted" => credit::apply_credit_adjusted(conn, event),
        "loan.granted" => credit::apply_legacy_loan_granted(conn, event),
        "loan.payment" => credit::apply_legacy_loan_payment(conn, event),
        "payment.received" => credit::apply_legacy_payment_received(conn, event),
        // Caja y gastos
        "cash.opened" => cash::apply_cash_open(conn, event),
        "cash.closed" => cash::apply_cash_close(conn, event),
        "cash.moved" => cash::apply_cash_move(conn, event),
        "expense.recorded" => cash::apply_expense_recorded(conn, event),
        "expense.voided" => cash::apply_expense_voided(conn, event),
        _ => return None,
    })
}

fn apply_usuarios_pedidos(conn: &Connection, event: &Event) -> Option<Result<()>> {
    Some(match event.kind.as_str() {
        // Usuarios y configuración
        "user.created" => users::apply_user_created(conn, event),
        "user.updated" => users::apply_user_updated(conn, event),
        "user.pin_changed" => users::apply_user_pin_changed(conn, event),
        "user.deactivated" | "user.disabled" => users::apply_user_disabled(conn, event),
        "auth.session_started" | "session.started" => users::apply_session_started(conn, event),
        "session.ended" | "auth.session_ended" => users::apply_session_ended(conn, event),
        "device.revoked" => users::apply_device_revocation(conn, event),
        "device.quarantine_resolved" => users::apply_quarantine_resolved(conn, event),
        "settings.updated" => users::apply_setting_updated(conn, event),
        // Pedidos y encargos (R68–R70)
        "order.created" => orders::apply_order_created(conn, event),
        "order.deposit_added" => orders::apply_order_deposit_added(conn, event),
        "order.ready" => orders::apply_order_ready(conn, event),
        "order.delivered" => orders::apply_order_delivered(conn, event),
        "order.cancelled" => orders::apply_order_cancelled(conn, event),
        // Promociones (R71)
        "promo.created" => promotions::apply_promo_created(conn, event),
        "promo.updated" => promotions::apply_promo_updated(conn, event),
        "promo.ended" => promotions::apply_promo_ended(conn, event),
        "promo.deleted" => promotions::apply_promo_deleted(conn, event),
        "customer.price_set" => promotions::apply_customer_price_set(conn, event),
        _ => return None,
    })
}

fn apply_canonico(conn: &Connection, event: &Event) -> Result<()> {
    apply_catalogo_ventas(conn, event)
        .or_else(|| apply_creditos_caja(conn, event))
        .or_else(|| apply_usuarios_pedidos(conn, event))
        // Eventos futuros o de nivel D sin proyección
        .unwrap_or(Ok(()))
}
