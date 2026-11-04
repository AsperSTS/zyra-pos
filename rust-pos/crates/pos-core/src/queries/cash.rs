//! Consultas de lectura para arqueos y estado de caja.

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::error::Result;

pub fn cash_status(conn: &Connection, device_id: &str) -> Result<Value> {
    let open = conn
        .query_row(
            "SELECT cs.id, cs.opened_at, cs.opening_cents FROM cash_sessions cs
             WHERE cs.device_id = ?1
               AND NOT EXISTS (SELECT 1 FROM cash_closes cc WHERE cc.session_id = cs.id)
             ORDER BY cs.opened_at DESC LIMIT 1",
            params![device_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            },
        )
        .optional()?;

    let Some((session_id, opened_at, opening_cents)) = open else {
        let last = conn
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
            .optional()?;
        return Ok(json!({"open": false, "last": last}));
    };

    let cash_sales: i64 = conn.query_row(
        "SELECT COALESCE(SUM(total_cents), 0) FROM sales
         WHERE device_id = ?1 AND payment_method = 'efectivo'
           AND status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = sales.id)
           AND created_at >= ?2",
        params![device_id, opened_at],
        |row| row.get(0),
    )?;
    let moves_in: i64 = conn.query_row(
        "SELECT COALESCE(SUM(amount_cents), 0) FROM cash_moves
         WHERE session_id = ?1 AND kind = 'in'",
        params![session_id],
        |row| row.get(0),
    )?;
    let moves_out: i64 = conn.query_row(
        "SELECT COALESCE(SUM(amount_cents), 0) FROM cash_moves
         WHERE session_id = ?1 AND kind = 'out'",
        params![session_id],
        |row| row.get(0),
    )?;
    let sales_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sales
         WHERE device_id = ?1 AND payment_method = 'efectivo'
           AND status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = sales.id)
           AND created_at >= ?2",
        params![device_id, opened_at],
        |row| row.get(0),
    )?;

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
        moves.push(row?);
    }

    Ok(json!({
        "open": true,
        "session": {
            "id": session_id,
            "opened_at": opened_at,
            "opening_cents": opening_cents,
        },
        "cash_sales_cents": cash_sales,
        "moves_in_cents": moves_in,
        "moves_out_cents": moves_out,
        "expected_cents": opening_cents + cash_sales + moves_in - moves_out,
        "sales_count": sales_count,
        "moves": moves,
    }))
}
