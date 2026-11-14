//! Cancelación atómica de ventas (R29, R30, R60).

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::auth::{self, Actor, Permission};
use crate::error::{CoreError, Result};
use crate::events::payloads::SaleCancelledPayload;
use crate::events::{EventKind, NewEvent};
use crate::ops::cash::{cash_effect, open_session, CASH_MOVE_OUT};
use crate::ops::returns::get_sale_net_cash;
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

    let mut batch = vec![NewEvent {
        kind: EventKind::SaleCancelled.into(),
        payload: serde_json::to_value(SaleCancelledPayload {
            sale_id: sale_id.to_string(),
            cancel_id: None,
            reason: reason.trim().to_string(),
            restored_stock: true,
        })?,
    }];
    let cash_out = cash_leaving_open_drawer(store, sale_id)?;
    if let Some((session_id, amount, folio)) = &cash_out {
        batch.push(cash_effect(
            session_id,
            *amount,
            CASH_MOVE_OUT,
            &format!("Cancelación venta {folio}"),
        )?);
    }
    store.emit_batch(Some(&actor.user_id), batch)?;

    Ok(json!({
        "ok": true,
        "cash_out_cents": cash_out.map(|(_, amount, _)| amount).unwrap_or(0),
    }))
}

/// R36, R37: efectivo que sale de la caja abierta al cancelar, como (turno, monto, folio).
///
/// Una venta de mostrador del turno abierto no necesita nada: al cancelarse deja de contar en
/// el esperado. Pero si su turno ya cerró (su corte quedó congelado), o si es la venta de un
/// pedido (su efectivo entró como movimiento de caja), el dinero que se regresa hoy sale de la
/// caja de hoy y debe quedar registrado; si no, el corte de hoy sale con faltante.
/// Sin caja abierta no hay turno que cuadrar y no se registra movimiento. Una venta del turno
/// todavía abierto de otro equipo tampoco: ese turno la descuenta de su propio esperado.
fn cash_leaving_open_drawer(store: &Store, sale_id: &str) -> Result<Option<(String, i64, String)>> {
    let (folio, sale_session, is_order_sale): (String, Option<String>, bool) =
        store.conn.query_row(
            "SELECT folio, cash_session_id, COALESCE(order_id, '') != '' FROM sales WHERE id = ?1",
            params![sale_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
    let Some((open_id, _, _)) = open_session(store)? else {
        return Ok(None);
    };
    let session_closed: bool = store.conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM cash_closes WHERE session_id = ?1)",
        params![sale_session],
        |r| r.get(0),
    )?;
    if !(is_order_sale || session_closed) {
        return Ok(None);
    }
    let amount = get_sale_net_cash(&store.conn, sale_id)?;
    Ok((amount > 0).then_some((open_id, amount, folio)))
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
        )?;
    if has_credit {
        return Err(CoreError::msg(
            "No se puede cancelar una venta a fiado; se resuelve desde Fiados.",
        ));
    }

    let has_refunds: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sale_refunds WHERE sale_id = ?1)",
        params![sale_id],
        |r| r.get(0),
    )?;
    if has_refunds {
        return Err(CoreError::msg(
            "No se puede cancelar una venta que ya tiene devoluciones registradas.",
        ));
    }

    Ok(())
}
