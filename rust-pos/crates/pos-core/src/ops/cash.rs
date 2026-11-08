//! Operaciones de caja, turnos y gastos (R35–R40, R60).

use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::{self, Actor, Permission};
use crate::error::{CoreError, Result};
use crate::events::{EventKind, NewEvent};
use crate::money::Cents;
use crate::store::Store;

pub fn open_cash(
    actor: &Actor,
    store: &mut Store,
    opening_cents: i64,
    note: &str,
) -> Result<Value> {
    auth::require(actor, Permission::AbrirCaja)?;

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
            payload: json!({
                "session": {
                    "id": session_id,
                    "device_id": store.device_id,
                    "opened_at": opened_at,
                    "opening_cents": opening_cents,
                    "note": note,
                }
            }),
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
    auth::require(actor, Permission::CerrarCaja)?;

    if let Some(c) = counted {
        if c.0 < 0 {
            return Err(CoreError::msg("El conteo no puede ser negativo."));
        }
    }
    let Some((session_id, _opened_at, opening_cents)) = open_session(store)? else {
        return Err(CoreError::msg("No hay caja abierta."));
    };

    // R36: Esperado solo con eventos vinculados a este turno (por cash_session_id)
    let cash_sales: i64 = store.conn.query_row(
        "SELECT COALESCE(SUM(total_cents), 0) FROM sales
         WHERE cash_session_id = ?1 AND payment_method = 'efectivo'
           AND (order_id IS NULL OR order_id = '')
           AND status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = sales.id)",
        params![session_id],
        |row| row.get(0),
    )?;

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
            payload: json!({
                "session_id": session_id,
                "closed_at": closed_at,
                "counted_cents": counted.map(|c| c.0),
                "expected_cents": expected,
                "difference_cents": difference,
                "uncounted": uncounted,
                "note": note,
            }),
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
    auth::require(actor, Permission::MovimientoCaja)?;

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
            payload: json!({
                "id": move_id,
                "session_id": session_id,
                "kind": kind,
                "amount_cents": amount_cents,
                "reason": reason.trim(),
                "created_at": store.clock.now_ms(),
                "device_id": store.device_id,
            }),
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
    auth::require(actor, Permission::RegistrarGasto)?;

    if amount_cents <= 0 {
        return Err(CoreError::msg("El gasto debe ser mayor que cero."));
    }
    let id = Uuid::now_v7().to_string();

    store.emit_batch(
        Some(&actor.user_id),
        vec![NewEvent {
            kind: EventKind::ExpenseRecorded.into(),
            payload: json!({
                "id": id,
                "category": category,
                "amount_cents": amount_cents,
                "note": note,
                "created_at": store.clock.now_ms(),
                "device_id": store.device_id,
            }),
        }],
    )?;

    Ok(json!({"id": id}))
}

/// Helper interno para operaciones autorizadas con efecto en efectivo (R40).
/// Usado por abonos, enganches, préstamos y devoluciones en su misma transacción.
pub(crate) fn cash_effect(
    device_id: &str,
    session_id: &str,
    amount_cents: i64,
    kind: &str,
    reason: &str,
    now_ms: i64,
) -> NewEvent {
    NewEvent {
        kind: EventKind::CashMoved.into(),
        payload: json!({
            "id": Uuid::now_v7().to_string(),
            "session_id": session_id,
            "kind": kind,
            "amount_cents": amount_cents,
            "reason": reason,
            "created_at": now_ms,
            "device_id": device_id,
        }),
    }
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
