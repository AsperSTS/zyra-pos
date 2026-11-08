//! Cancelación atómica de ventas (R29, R30, R60).

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::auth::{self, Actor, Permission};
use crate::error::{CoreError, Result};
use crate::events::payloads::SaleCancelledPayload;
use crate::events::{EventKind, NewEvent};
use crate::store::Store;

/// Cancela una venta cerrada si no tiene fiado ni devoluciones (R29, R30).
/// Exige permiso `CancelarVenta` y confirmación/step-up de contraseña (R60).
pub fn cancel_sale(actor: &Actor, store: &mut Store, sale_id: &str, reason: &str) -> Result<Value> {
    auth::require(actor, Permission::CancelarVenta, store.clock.now_ms())?;

    if reason.trim().is_empty() {
        return Err(CoreError::msg(
            "Cancelar una venta requiere un motivo por escrito.",
        ));
    }

    validate_can_cancel(&store.conn, sale_id)?;

    store.emit_batch(
        Some(&actor.user_id),
        vec![NewEvent {
            kind: EventKind::SaleCancelled.into(),
            payload: serde_json::to_value(SaleCancelledPayload {
                sale_id: sale_id.to_string(),
                cancel_id: None,
                reason: reason.trim().to_string(),
                restored_stock: true,
            })?,
        }],
    )?;

    Ok(json!({"ok": true}))
}

fn validate_can_cancel(conn: &Connection, sale_id: &str) -> Result<()> {
    let status = conn
        .query_row(
            "SELECT CASE WHEN EXISTS (SELECT 1 FROM sale_cancellations WHERE sale_id = ?1) THEN 'cancelada' ELSE status END FROM sales WHERE id = ?1",
            params![sale_id],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    match status.as_deref() {
        None => return Err(CoreError::msg("La venta no existe.")),
        Some("cancelada") => return Err(CoreError::msg("La venta ya está cancelada.")),
        _ => {}
    }

    let has_credit: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sale_payments WHERE sale_id = ?1 AND method = 'fiado') OR (SELECT payment_method = 'fiado' FROM sales WHERE id = ?1)",
            params![sale_id],
            |r| r.get(0),
        )
        .unwrap_or(false);
    if has_credit {
        return Err(CoreError::msg(
            "No se puede cancelar una venta a fiado; se resuelve desde Fiados.",
        ));
    }

    let has_refunds: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sale_refunds WHERE sale_id = ?1)",
            params![sale_id],
            |r| r.get(0),
        )
        .unwrap_or(false);
    if has_refunds {
        return Err(CoreError::msg(
            "No se puede cancelar una venta que ya tiene devoluciones registradas.",
        ));
    }

    Ok(())
}
