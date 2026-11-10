//! Cálculo del efectivo de un turno de caja (R36). Es la ÚNICA fuente del esperado: la pantalla
//! de Caja (`cash_status`) y el cierre (`ops::close_cash`) usan estas mismas consultas, para que
//! lo que se ve y lo que se congela al cerrar nunca difieran.

use rusqlite::{params, Connection};

use crate::error::Result;

/// Ventas que cuentan para la caja: del turno, de mostrador (no pedidos), cerradas y no canceladas.
const COUNTED_SALE: &str = "s.cash_session_id = ?1
    AND (s.order_id IS NULL OR s.order_id = '')
    AND s.status = 'cerrada'
    AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)";

/// Efectivo de un turno, en centavos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionCash {
    /// Efectivo cobrado en ventas, ya sin el cambio entregado (pagos mixtos incluidos).
    pub cash_sales_cents: i64,
    pub moves_in_cents: i64,
    /// Retiros y salidas a caja fuerte.
    pub moves_out_cents: i64,
    /// Ventas del turno con parte en efectivo.
    pub sales_count: i64,
    /// Fondo inicial + ventas en efectivo + entradas − retiros.
    pub expected_cents: i64,
}

/// Una consulta de suma o conteo con el turno como único parámetro.
fn scalar(conn: &Connection, sql: &str, session_id: &str) -> Result<i64> {
    Ok(conn.query_row(sql, params![session_id], |row| row.get(0))?)
}

/// Efectivo de ventas del turno: lo pagado en efectivo menos el cambio. Las ventas viejas sin
/// desglose de pagos cuentan por su método de pago.
fn cash_sales(conn: &Connection, session_id: &str) -> Result<i64> {
    let from_payments = scalar(
        conn,
        &format!(
            "SELECT COALESCE(SUM(sp.amount_cents), 0)
             FROM sale_payments sp JOIN sales s ON s.id = sp.sale_id
             WHERE {COUNTED_SALE} AND sp.method = 'efectivo'"
        ),
        session_id,
    )?;
    let legacy = scalar(
        conn,
        &format!(
            "SELECT COALESCE(SUM(s.total_cents), 0) FROM sales s
             WHERE {COUNTED_SALE} AND s.payment_method = 'efectivo'
               AND NOT EXISTS (SELECT 1 FROM sale_payments sp WHERE sp.sale_id = s.id)"
        ),
        session_id,
    )?;
    let change = scalar(
        conn,
        &format!("SELECT COALESCE(SUM(s.change_cents), 0) FROM sales s WHERE {COUNTED_SALE}"),
        session_id,
    )?;
    Ok(from_payments + legacy - change)
}

fn sales_count(conn: &Connection, session_id: &str) -> Result<i64> {
    scalar(
        conn,
        &format!(
            "SELECT COUNT(DISTINCT s.id) FROM sales s
             WHERE {COUNTED_SALE}
               AND (s.payment_method = 'efectivo'
                    OR EXISTS (SELECT 1 FROM sale_payments sp
                               WHERE sp.sale_id = s.id AND sp.method = 'efectivo'))"
        ),
        session_id,
    )
}

fn moves_total(conn: &Connection, session_id: &str, kinds: &str) -> Result<i64> {
    scalar(
        conn,
        &format!(
            "SELECT COALESCE(SUM(amount_cents), 0) FROM cash_moves
             WHERE session_id = ?1 AND kind IN ({kinds})"
        ),
        session_id,
    )
}

/// Efectivo del turno `session_id`, que abrió con `opening_cents`.
pub fn session_cash(
    conn: &Connection,
    session_id: &str,
    opening_cents: i64,
) -> Result<SessionCash> {
    let cash_sales_cents = cash_sales(conn, session_id)?;
    let moves_in_cents = moves_total(conn, session_id, "'in'")?;
    let moves_out_cents = moves_total(conn, session_id, "'out', 'drop'")?;
    Ok(SessionCash {
        cash_sales_cents,
        moves_in_cents,
        moves_out_cents,
        sales_count: sales_count(conn, session_id)?,
        expected_cents: opening_cents + cash_sales_cents + moves_in_cents - moves_out_cents,
    })
}
