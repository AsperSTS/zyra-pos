//! Operaciones de caja, turnos y gastos (R35–R40, R60).

use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::{self, Actor, Permission};
use crate::error::{CoreError, Result};
use crate::events::payloads::{
    CashClosedPayload, CashMovedPayload, CashOpenedPayload, ExpenseRecordedPayload,
};
use crate::events::{EventKind, NewEvent};
use crate::money::Cents;
use crate::store::Store;

pub const CASH_MOVE_IN: &str = "in";
pub const CASH_MOVE_OUT: &str = "out";

pub fn open_cash(
    actor: &Actor,
    store: &mut Store,
    opening_cents: i64,
    note: &str,
) -> Result<Value> {
    auth::require(actor, Permission::AbrirCaja, store.clock.now_ms())?;

    if opening_cents < 0 {
        return Err(CoreError::msg("El fondo no puede ser negativo."));
    }
    if let Some(open) = open_session(store)? {
        return Err(CoreError::msg(format!(
            "Ya hay una caja abierta desde {}.",
            open.1
        )));
    }
    let session_id = Uuid::now_v7().to_string();
    let opened_at = store.clock.now_ms();

    store.emit_batch(
        Some(&actor.user_id),
        vec![NewEvent {
            kind: EventKind::CashOpened.into(),
            payload: serde_json::to_value(CashOpenedPayload {
                session_id: session_id.clone(),
                cashier_id: actor.user_id.clone(),
                initial_cents: Cents(opening_cents),
                opened_at,
                note: note.to_string(),
            })?,
        }],
    )?;

    Ok(json!({"id": session_id}))
}

/// Cierra el turno de caja. Con `counted = None`, se realiza un cierre sin conteo (R38).
pub fn close_cash(
    actor: &Actor,
    store: &mut Store,
    counted: Option<Cents>,
    note: &str,
) -> Result<Value> {
    // R38, R60: Cerrar caja es riesgoso y requiere confirmación reciente
    auth::require(actor, Permission::CerrarCaja, store.clock.now_ms())?;

    if let Some(c) = counted {
        if c.0 < 0 {
            return Err(CoreError::msg("El conteo no puede ser negativo."));
        }
    }
    let Some((session_id, _opened_at, opening_cents)) = open_session(store)? else {
        return Err(CoreError::msg("No hay caja abierta."));
    };

    // R36: Esperado solo con eventos vinculados a este turno (por cash_session_id), incluyendo pagos mixtos
    let cash_from_payments: i64 = store.conn.query_row(
        "SELECT COALESCE(SUM(sp.amount_cents), 0)
         FROM sale_payments sp
         JOIN sales s ON s.id = sp.sale_id
         WHERE s.cash_session_id = ?1
           AND sp.method = 'efectivo'
           AND (s.order_id IS NULL OR s.order_id = '')
           AND s.status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)",
        params![session_id],
        |row| row.get(0),
    )?;
    let legacy_cash_sales: i64 = store.conn.query_row(
        "SELECT COALESCE(SUM(s.total_cents), 0)
         FROM sales s
         WHERE s.cash_session_id = ?1
           AND s.payment_method = 'efectivo'
           AND (s.order_id IS NULL OR s.order_id = '')
           AND s.status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)
           AND NOT EXISTS (SELECT 1 FROM sale_payments sp WHERE sp.sale_id = s.id)",
        params![session_id],
        |row| row.get(0),
    )?;
    let total_change: i64 = store.conn.query_row(
        "SELECT COALESCE(SUM(s.change_cents), 0)
         FROM sales s
         WHERE s.cash_session_id = ?1
           AND (s.order_id IS NULL OR s.order_id = '')
           AND s.status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)",
        params![session_id],
        |row| row.get(0),
    )?;
    let cash_sales = cash_from_payments + legacy_cash_sales - total_change;

    // Movimientos de entrada y salida/retiro ('in' suma; 'out' y 'drop' restan)
    let moves: i64 = store.conn.query_row(
        "SELECT COALESCE(SUM(CASE WHEN kind = 'in' THEN amount_cents ELSE -amount_cents END), 0)
         FROM cash_moves WHERE session_id = ?1",
        params![session_id],
        |row| row.get(0),
    )?;

    let expected = opening_cents + cash_sales + moves;
    let difference = counted.map(|c| c.0 - expected).unwrap_or(0);
    let closed_at = store.clock.now_ms();
    let uncounted = counted.is_none();

    store.emit_batch(
        Some(&actor.user_id),
        vec![NewEvent {
            kind: EventKind::CashClosed.into(),
            payload: serde_json::to_value(CashClosedPayload {
                session_id: session_id.clone(),
                closed_by: actor.user_id.clone(),
                closed_at,
                declared_cents: counted,
                expected_cents: Cents(expected),
                difference_cents: Cents(difference),
                note: note.to_string(),
            })?,
        }],
    )?;

    Ok(json!({
        "session_id": session_id,
        "expected_cents": expected,
        "counted_cents": counted.map(|c| c.0),
        "difference_cents": difference,
        "uncounted": uncounted,
    }))
}

pub fn add_cash_move(
    actor: &Actor,
    store: &mut Store,
    kind: &str,
    amount_cents: i64,
    reason: &str,
) -> Result<Value> {
    // R39, R60: Movimiento manual de caja exige motivo y es riesgoso
    auth::require(actor, Permission::MovimientoCaja, store.clock.now_ms())?;

    if amount_cents <= 0 {
        return Err(CoreError::msg("El monto debe ser mayor que cero."));
    }
    if kind != "in" && kind != "out" && kind != "drop" {
        return Err(CoreError::msg(
            "El movimiento debe ser 'in', 'out' o 'drop'.",
        ));
    }
    if reason.trim().is_empty() {
        return Err(CoreError::msg("Escriba el motivo del movimiento de caja."));
    }

    let Some((session_id, _, _)) = open_session(store)? else {
        return Err(CoreError::msg("No hay caja abierta."));
    };

    let move_id = Uuid::now_v7().to_string();
    store.emit_batch(
        Some(&actor.user_id),
        vec![NewEvent {
            kind: EventKind::CashMoved.into(),
            payload: serde_json::to_value(CashMovedPayload {
                move_id: move_id.clone(),
                session_id,
                kind: kind.to_string(),
                amount_cents: Cents(amount_cents),
                reason: reason.trim().to_string(),
                authorized_by: None,
            })?,
        }],
    )?;

    Ok(json!({"id": move_id}))
}

pub fn add_expense(
    actor: &Actor,
    store: &mut Store,
    category: &str,
    amount_cents: i64,
    note: &str,
) -> Result<Value> {
    auth::require(actor, Permission::RegistrarGasto, store.clock.now_ms())?;

    if amount_cents <= 0 {
        return Err(CoreError::msg("El gasto debe ser mayor que cero."));
    }
    let id = Uuid::now_v7().to_string();

    store.emit_batch(
        Some(&actor.user_id),
        vec![NewEvent {
            kind: EventKind::ExpenseRecorded.into(),
            payload: serde_json::to_value(ExpenseRecordedPayload {
                expense_id: id.clone(),
                session_id: None,
                category: category.to_string(),
                amount_cents: Cents(amount_cents),
                description: note.to_string(),
                recipient: None,
            })?,
        }],
    )?;

    Ok(json!({"id": id}))
}

/// Helper interno para operaciones autorizadas con efecto en efectivo (R40).
/// Usado por abonos, enganches, préstamos y devoluciones en su misma transacción.
pub(crate) fn cash_effect(
    session_id: &str,
    amount_cents: i64,
    kind: &str,
    reason: &str,
) -> Result<NewEvent> {
    Ok(NewEvent {
        kind: EventKind::CashMoved.into(),
        payload: serde_json::to_value(CashMovedPayload {
            move_id: Uuid::now_v7().to_string(),
            session_id: session_id.to_string(),
            kind: kind.to_string(),
            amount_cents: Cents(amount_cents),
            reason: reason.to_string(),
            authorized_by: None,
        })?,
    })
}

pub fn open_session(store: &Store) -> Result<Option<(String, i64, i64)>> {
    let open = store
        .conn
        .query_row(
            "SELECT cs.id, cs.opened_at, cs.opening_cents FROM cash_sessions cs
             WHERE cs.device_id = ?1
               AND NOT EXISTS (SELECT 1 FROM cash_closes cc WHERE cc.session_id = cs.id)
             ORDER BY cs.opened_at DESC LIMIT 1",
            params![store.device_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    Ok(open)
}
