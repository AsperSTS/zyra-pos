//! Turnos que Eleventa dejó abiertos: se importan cerrados sin conteo (R38).
//!
//! Decisión del dueño (16 nov 2026): la tienda empieza su primer día en Zyra con la caja
//! cerrada. Un turno viejo sin cerrar obligaría a cerrarlo a mano antes de poder vender.
//! El cierre va fechado en el último movimiento del turno, no en el día de la importación.

use std::sync::Arc;

use pos_core::events::payloads::CashClosedPayload;
use pos_core::money::Cents;
use pos_core::queries::cash_session::session_cash;
use pos_core::{CoreError, FixedClock, NewEvent, Result, Store};
use rusqlite::params;

const NOTE: &str = "Migrado de Eleventa. Turno que quedó abierto: cierre sin conteo.";

struct OpenShift {
    id: String,
    cashier: String,
    opening_cents: i64,
    last_activity: i64,
}

fn open_shifts(store: &Store) -> Result<Vec<OpenShift>> {
    let mut stmt = store.conn.prepare(
        "SELECT cs.id, cs.cashier_id, cs.opening_cents,
                MAX(cs.opened_at,
                    COALESCE((SELECT MAX(created_at) FROM sales WHERE cash_session_id = cs.id), 0),
                    COALESCE((SELECT MAX(created_at) FROM cash_moves WHERE session_id = cs.id), 0))
         FROM cash_sessions cs
         WHERE NOT EXISTS (SELECT 1 FROM cash_closes cc WHERE cc.session_id = cs.id)
         ORDER BY cs.opened_at",
    )?;
    let rows = stmt.query_map(params![], |r| {
        Ok(OpenShift {
            id: r.get(0)?,
            cashier: r.get(1)?,
            opening_cents: r.get(2)?,
            last_activity: r.get(3)?,
        })
    })?;
    rows.collect::<std::result::Result<Vec<_>, _>>()
        .map_err(CoreError::from)
}

/// Cierra sin conteo cada turno importado que sigue abierto. Devuelve cuántos cerró.
pub(crate) fn close_open_shifts(store: &mut Store, clock: &Arc<FixedClock>) -> Result<usize> {
    let shifts = open_shifts(store)?;
    for s in &shifts {
        // R36: el esperado sale de la misma consulta que usa la pantalla de Caja.
        let expected = session_cash(&store.conn, &s.id, s.opening_cents)?.expected_cents;
        clock.set(s.last_activity);
        let payload = CashClosedPayload {
            session_id: s.id.clone(),
            closed_by: s.cashier.clone(),
            closed_at: s.last_activity,
            declared_cents: None,
            expected_cents: Cents(expected),
            difference_cents: Cents(0),
            note: NOTE.to_string(),
        };
        let value = serde_json::to_value(payload).map_err(|e| CoreError::msg(e.to_string()))?;
        store.emit_batch(None, vec![NewEvent::new("cash.closed", value)])?;
    }
    Ok(shifts.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pos_core::events::payloads::{CashMovedPayload, CashOpenedPayload};

    fn emit(store: &mut Store, kind: &str, payload: impl serde::Serialize) {
        let value = serde_json::to_value(payload).unwrap();
        store
            .emit_batch(None, vec![NewEvent::new(kind, value)])
            .unwrap();
    }

    fn abrir_turno_con_entrada(store: &mut Store, clock: &Arc<FixedClock>) {
        clock.set(1_000);
        let opened = CashOpenedPayload {
            session_id: "ELV-TURNO-9".into(),
            cashier_id: "u1".into(),
            initial_cents: Cents(50_000),
            opened_at: 1_000,
            note: String::new(),
        };
        emit(store, "cash.opened", opened);
        clock.set(5_000);
        let moved = CashMovedPayload {
            move_id: "ELV-MOV-1".into(),
            session_id: "ELV-TURNO-9".into(),
            kind: "in".into(),
            amount_cents: Cents(2_500),
            reason: "Cambio".into(),
            authorized_by: None,
        };
        emit(store, "cash.moved", moved);
    }

    // R38
    #[test]
    fn el_turno_que_quedo_abierto_se_importa_cerrado_sin_conteo() {
        let clock = Arc::new(FixedClock::new(0));
        let mut store = Store::open_memory_with_clock("import-test", clock.clone()).unwrap();
        abrir_turno_con_entrada(&mut store, &clock);

        assert_eq!(close_open_shifts(&mut store, &clock).unwrap(), 1);

        let (declared, expected, closed_at): (Option<i64>, i64, i64) = store
            .conn
            .query_row(
                "SELECT declared_cents, expected_cents, closed_at FROM cash_closes
                 WHERE session_id = 'ELV-TURNO-9'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(declared, None, "sin conteo: no hay monto declarado");
        assert_eq!(expected, 52_500, "fondo más la entrada");
        assert_eq!(closed_at, 5_000, "fechado en el último movimiento");
        assert_eq!(close_open_shifts(&mut store, &clock).unwrap(), 0);
    }
}
