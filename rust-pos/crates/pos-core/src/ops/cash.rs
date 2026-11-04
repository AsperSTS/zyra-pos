//! Operaciones de caja, turnos y gastos (R35–R40, R60).

use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::{self, Actor, Permission};
use crate::error::{CoreError, Result};
use crate::events::NewEvent;
use crate::now_ms;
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
    let opened_at = now_ms();

    store.emit_batch(
        Some(&actor.user_id),
        vec![NewEvent {
            kind: "cash.opened".into(),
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

pub fn close_cash(
    actor: &Actor,
    store: &mut Store,
    counted_cents: i64,
    note: &str,
) -> Result<Value> {
    // R38, R60: Cerrar caja es riesgoso y requiere confirmación reciente
    auth::require(actor, Permission::CerrarCaja)?;

    if counted_cents < 0 {
        return Err(CoreError::msg("El conteo no puede ser negativo."));
    }
    let Some((session_id, opened_at, opening_cents)) = open_session(store)? else {
        return Err(CoreError::msg("No hay caja abierta."));
    };

    let cash_sales: i64 = store.conn.query_row(
        "SELECT COALESCE(SUM(total_cents), 0) FROM sales
         WHERE device_id = ?1 AND payment_method = 'efectivo'
           AND status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = sales.id)
           AND created_at >= ?2",
        params![store.device_id, opened_at],
        |row| row.get(0),
    )?;
    let moves: i64 = store.conn.query_row(
        "SELECT COALESCE(SUM(CASE WHEN kind = 'in' THEN amount_cents ELSE -amount_cents END), 0)
         FROM cash_moves WHERE session_id = ?1",
        params![session_id],
        |row| row.get(0),
    )?;
    let expected = opening_cents + cash_sales + moves;
    let difference = counted_cents - expected;
    let closed_at = now_ms();

    store.emit_batch(
        Some(&actor.user_id),
        vec![NewEvent {
            kind: "cash.closed".into(),
            payload: json!({
                "session_id": session_id,
                "closed_at": closed_at,
                "counted_cents": counted_cents,
                "expected_cents": expected,
                "difference_cents": difference,
                "note": note,
            }),
        }],
    )?;

    Ok(json!({
        "session_id": session_id,
        "expected_cents": expected,
        "counted_cents": counted_cents,
        "difference_cents": difference,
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
    if kind != "in" && kind != "out" {
        return Err(CoreError::msg("El movimiento debe ser 'in' o 'out'."));
    }
    let Some((session_id, _, _)) = open_session(store)? else {
        return Err(CoreError::msg("No hay caja abierta."));
    };
    let move_id = Uuid::now_v7().to_string();

    store.emit_batch(
        Some(&actor.user_id),
        vec![NewEvent {
            kind: "cash.moved".into(),
            payload: json!({
                "id": move_id,
                "session_id": session_id,
                "kind": kind,
                "amount_cents": amount_cents,
                "reason": reason,
                "created_at": now_ms(),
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
            kind: "expense.recorded".into(),
            payload: json!({
                "id": id,
                "category": category,
                "amount_cents": amount_cents,
                "note": note,
                "created_at": now_ms(),
                "device_id": store.device_id,
            }),
        }],
    )?;

    Ok(json!({"id": id}))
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
