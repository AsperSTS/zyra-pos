//! Consultas de lectura para arqueos y estado de caja.

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use super::cash_session::session_cash;
use crate::error::Result;

/// Turno abierto de un equipo: (id, abierto a las, fondo inicial).
fn open_session_of(conn: &Connection, device_id: &str) -> Result<Option<(String, i64, i64)>> {
    Ok(conn
        .query_row(
            "SELECT cs.id, cs.opened_at, cs.opening_cents FROM cash_sessions cs
             WHERE cs.device_id = ?1
               AND NOT EXISTS (SELECT 1 FROM cash_closes cc WHERE cc.session_id = cs.id)
             ORDER BY cs.opened_at DESC LIMIT 1",
            params![device_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?)
}

/// Último turno del equipo, para mostrar el último corte cuando la caja está cerrada.
fn last_session_of(conn: &Connection, device_id: &str) -> Result<Option<Value>> {
    Ok(conn
        .query_row(
            "SELECT cs.id, cs.opened_at, cc.closed_at, cs.opening_cents, cc.declared_cents,
                    cc.expected_cents, cc.difference_cents
             FROM cash_sessions cs
             LEFT JOIN cash_closes cc ON cc.session_id = cs.id
             WHERE cs.device_id = ?1
             ORDER BY cs.opened_at DESC LIMIT 1",
            params![device_id],
            |row| {
                Ok(json!({
                    "id": row.get::<_, String>(0)?,
                    "opened_at": row.get::<_, i64>(1)?,
                    "closed_at": row.get::<_, Option<i64>>(2)?,
                    "opening_cents": row.get::<_, i64>(3)?,
                    "counted_cents": row.get::<_, Option<i64>>(4)?,
                    "expected_cents": row.get::<_, Option<i64>>(5)?,
                    "difference_cents": row.get::<_, Option<i64>>(6)?,
                }))
            },
        )
        .optional()?)
}

/// Movimientos manuales del turno, del más nuevo al más viejo, con el motivo listo para mostrar.
fn session_moves(conn: &Connection, session_id: &str) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT id, kind, amount_cents, reason, created_at FROM cash_moves
         WHERE session_id = ?1 ORDER BY created_at DESC",
    )?;
    let rows = stmt.query_map(params![session_id], |row| {
        Ok(json!({
            "id": row.get::<_, String>(0)?,
            "kind": row.get::<_, String>(1)?,
            "amount_cents": row.get::<_, i64>(2)?,
            "reason": row.get::<_, String>(3)?,
            "created_at": row.get::<_, i64>(4)?,
        }))
    })?;
    let mut moves = Vec::new();
    for row in rows {
        let mut mv = row?;
        let shown = readable_reason(conn, mv["reason"].as_str().unwrap_or_default())?;
        mv["reason"] = json!(shown);
        moves.push(mv);
    }
    Ok(moves)
}

/// Estado de la caja de un equipo: abierta (con el esperado de R36) o cerrada (con el último corte).
pub fn cash_status(conn: &Connection, device_id: &str) -> Result<Value> {
    let Some((session_id, opened_at, opening_cents)) = open_session_of(conn, device_id)? else {
        return Ok(json!({"open": false, "last": last_session_of(conn, device_id)?}));
    };
    let cash = session_cash(conn, &session_id, opening_cents)?;
    Ok(json!({
        "open": true,
        // Forma de `dto::CashStatus` que lee la UI; las claves planas siguen para el corte combinado.
        "session": {
            "id": session_id,
            "opened_at": opened_at,
            "opening_cents": opening_cents,
        },
        "session_id": session_id,
        "opened_at": opened_at,
        "opening_cents": opening_cents,
        "cash_sales_cents": cash.cash_sales_cents,
        "sales_count": cash.sales_count,
        "moves_in_cents": cash.moves_in_cents,
        "moves_out_cents": cash.moves_out_cents,
        "expected_cents": cash.expected_cents,
        "moves": session_moves(conn, &session_id)?,
    }))
}

/// Consulta cierres de caja que tuvieron diferencia real (excluye cierres sin conteo R38).
pub fn sessions_with_difference(conn: &Connection, device_id: Option<&str>) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT cs.id, cs.device_id, cs.opened_at, cc.closed_at,
                cc.declared_cents, cc.expected_cents, cc.difference_cents
         FROM cash_sessions cs
         JOIN cash_closes cc ON cc.session_id = cs.id
         WHERE (?1 IS NULL OR cs.device_id = ?1)
           AND cc.declared_cents IS NOT NULL
           AND cc.difference_cents != 0
         ORDER BY cc.closed_at DESC",
    )?;

    let rows = stmt.query_map(params![device_id], |r| {
        Ok(json!({
            "session_id": r.get::<_, String>(0)?,
            "device_id": r.get::<_, String>(1)?,
            "opened_at": r.get::<_, i64>(2)?,
            "closed_at": r.get::<_, i64>(3)?,
            "declared_cents": r.get::<_, i64>(4)?,
            "expected_cents": r.get::<_, i64>(5)?,
            "difference_cents": r.get::<_, i64>(6)?,
        }))
    })?;

    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Vista combinada de todas las cajas abiertas para el dueño (R35).
pub fn combined_cash_status(conn: &Connection) -> Result<Value> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT cs.device_id FROM cash_sessions cs
         WHERE NOT EXISTS (SELECT 1 FROM cash_closes cc WHERE cc.session_id = cs.id)
         ORDER BY cs.device_id ASC",
    )?;
    let devices = stmt
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;

    let mut sessions = Vec::new();
    let mut total_expected_cents = 0i64;
    let mut total_opening_cents = 0i64;

    for dev in &devices {
        let mut status = cash_status(conn, dev)?;
        if status.get("opening_cents").is_some() {
            // La UI (`CashBox`) muestra de qué equipo es cada caja.
            status["device_id"] = json!(dev);
            status["device_name"] = json!(super::devices::device_label(conn, dev)?);
            total_expected_cents += status["expected_cents"].as_i64().unwrap_or(0);
            total_opening_cents += status["opening_cents"].as_i64().unwrap_or(0);
            sessions.push(status);
        }
    }

    Ok(json!({
        "open_boxes_count": sessions.len(),
        "total_expected_cents": total_expected_cents,
        "total_opening_cents": total_opening_cents,
        "boxes": sessions,
    }))
}

pub fn list_cash_closes(conn: &Connection, limit: i64) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT cs.id, cs.device_id, cs.opened_at, cc.closed_at, cs.opening_cents,
                cc.declared_cents, cc.expected_cents, cc.difference_cents, cc.note
         FROM cash_sessions cs
         JOIN cash_closes cc ON cc.session_id = cs.id
         ORDER BY cc.closed_at DESC
         LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![limit], |r| {
        Ok(json!({
            "session_id": r.get::<_, String>(0)?,
            "device_id": r.get::<_, String>(1)?,
            "opened_at": r.get::<_, i64>(2)?,
            "closed_at": r.get::<_, i64>(3)?,
            "opening_cents": r.get::<_, i64>(4)?,
            "declared_cents": r.get::<_, Option<i64>>(5)?,
            "expected_cents": r.get::<_, Option<i64>>(6)?,
            "difference_cents": r.get::<_, Option<i64>>(7)?,
            "note": r.get::<_, Option<String>>(8)?,
        }))
    })?;

    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Motivos que `ops` guarda con un identificador interno al final, y cómo mostrarlos. Los
/// eventos conservan el id; al mostrarlos se cambia por el nombre del cliente.
const REASONS_WITH_ID: [(&str, &str, bool); 3] = [
    // (prefijo guardado, texto mostrado, el id es de un crédito y no de un cliente)
    ("Abono de cliente: ", "Abono de", false),
    ("Abono al crédito ", "Abono al crédito de", true),
    ("Enganche del crédito ", "Enganche del crédito de", true),
];

/// Motivo de un movimiento de caja listo para mostrar: nunca enseña un id interno.
fn readable_reason(conn: &Connection, reason: &str) -> Result<String> {
    for (prefix, shown, is_credit) in REASONS_WITH_ID {
        let Some(id) = reason.strip_prefix(prefix) else {
            continue;
        };
        let sql = if is_credit {
            "SELECT c.name FROM credits cr JOIN customers c ON c.id = cr.customer_id
             WHERE cr.credit_id = ?1"
        } else {
            "SELECT name FROM customers WHERE id = ?1"
        };
        let name: Option<String> = conn
            .query_row(sql, params![id.trim()], |row| row.get(0))
            .optional()?;
        return Ok(match name.filter(|n| !n.trim().is_empty()) {
            Some(name) => format!("{shown} {name}"),
            None => shown.trim_end_matches(" de").to_string(),
        });
    }
    Ok(reason.to_string())
}
