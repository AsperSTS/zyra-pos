//! Conversión de ventas, turnos de caja, movimientos y devoluciones a eventos v2.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use pos_core::events::payloads::{
    CashClosedPayload, CashMovedPayload, CashOpenedPayload, SaleRefundedPayload,
};
use pos_core::money::Cents;
use pos_core::{CoreError, EventKind, FixedClock, NewEvent, Result, Store};
use rusqlite::Connection;

use super::catalog::{import_products, map_categories, map_first_seen, map_users};
use super::changes::{Change, ChangesTracker};
use super::normalize::timestamp_ms;
use super::sales::import_sales;
use super::source::{self, CashMovement, Refund, SaleTicket, SaleTicketArticle, Shift};
use super::SourceData;
use crate::fdb::FdbFile;

pub fn product_id(elv_id: i64) -> String {
    format!("ELV-{elv_id}")
}

fn fail(e: impl std::fmt::Display) -> CoreError {
    CoreError::msg(e.to_string())
}

pub(crate) fn convert_all(
    db: &FdbFile,
    src: &SourceData,
    store: &mut Store,
    clock: &Arc<FixedClock>,
    changes: &mut ChangesTracker,
    progress: &impl Fn(f32, &str),
) -> Result<()> {
    progress(0.05, "Leyendo tablas del archivo Firebird");
    let depts = source::departments(db).map_err(fail)?;
    let mut u_list = source::users(db).map_err(fail)?;
    if src.anonymous {
        super::anonymize::scrub_users(&mut u_list);
    }

    progress(0.15, "Normalizando categorías y usuarios");
    let users = map_users(&u_list);
    let category_of = map_categories(&store.conn, &depts, changes)?;
    let first_seen = map_first_seen(&src.history, &src.prods);
    let uncancelled_sales = map_uncancelled_sales(&src.sales, &src.articles);

    progress(0.30, "Importando catálogo de productos y stock inicial");
    let code_to_pid = import_products(
        store,
        clock,
        &src.prods,
        &src.bals,
        &category_of,
        &first_seen,
        &uncancelled_sales,
        changes,
    )?;

    progress(0.50, "Importando turnos y movimientos de caja");
    import_cash(store, clock, &src.shifts, &src.moves, &users, changes)?;

    progress(0.70, "Importando ventas y cancelaciones");
    import_sales(
        store,
        clock,
        &src.sales,
        &src.articles,
        &code_to_pid,
        &users,
        changes,
    )?;

    progress(0.90, "Importando devoluciones y generadores");
    import_refunds(store, clock, &src.refunds)?;
    super::open_shifts::close_open_shifts(store, clock)?;
    save_generators(&store.conn, db)?;
    sync_sale_seq(&store.conn)?;

    progress(1.0, "Importación completada");
    Ok(())
}

pub(crate) fn sync_sale_seq(conn: &Connection) -> Result<()> {
    let max_folio: i64 = conn
        .query_row("SELECT COALESCE(MAX(sale_number), 0) FROM sales", [], |r| {
            r.get(0)
        })
        .map_err(fail)?;
    conn.execute(
        "INSERT INTO meta (key, value) VALUES ('sale_seq', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![max_folio.to_string()],
    )
    .map_err(fail)?;
    Ok(())
}

pub(crate) fn map_uncancelled_sales(
    sales: &[SaleTicket],
    articles: &[SaleTicketArticle],
) -> HashMap<String, i64> {
    let mut uncancelled_tids = HashSet::new();
    for s in sales {
        if !s.is_open && !s.is_cancelled {
            uncancelled_tids.insert(s.id);
        }
    }
    let mut map: HashMap<String, i64> = HashMap::new();
    for a in articles {
        if uncancelled_tids.contains(&a.ticket_id) {
            let code = a.product_code.trim().to_string();
            let qty = a
                .quantity
                .and_then(|q| super::normalize::float_to_milli(q).map(|r| r.value))
                .unwrap_or(0);
            *map.entry(code).or_insert(0) += qty;
        }
    }
    map
}

fn collect_faltantes(
    moves: &[CashMovement],
    changes: &mut ChangesTracker,
    conn: &Connection,
) -> Result<HashMap<i64, i64>> {
    let mut faltante = HashMap::new();
    for m in moves {
        if m.description
            .to_lowercase()
            .starts_with("efectivo faltante")
        {
            if let Some(amt) = changes.money(
                conn,
                "cash_sessions",
                &m.shift_id.to_string(),
                "faltante",
                m.amount,
            )? {
                *faltante.entry(m.shift_id).or_insert(0) += amt;
            }
        }
    }
    for (shift_id, missing) in &faltante {
        changes.record(
            conn,
            Change::new(
                "cash_sessions",
                &shift_id.to_string(),
                "faltante",
                Some(&missing.to_string()),
                None,
                "faltante_no_importado_cierre_sin_conteo",
            ),
        )?;
    }
    Ok(faltante)
}

fn import_shifts(
    store: &mut Store,
    clock: &Arc<FixedClock>,
    shifts: &[Shift],
    faltante: &HashMap<i64, i64>,
    users: &HashMap<i64, String>,
    changes: &mut ChangesTracker,
) -> Result<()> {
    let mut sorted: Vec<&Shift> = shifts.iter().collect();
    sorted.sort_by_key(|s| s.id);
    for s in sorted {
        let cashier = s
            .cashier_id
            .and_then(|id| users.get(&id))
            .cloned()
            .unwrap_or_default();
        let missing = faltante.get(&s.id).copied().unwrap_or(0);
        emit_single_shift(store, clock, s, missing, cashier, changes)?;
    }
    Ok(())
}

fn emit_single_shift(
    store: &mut Store,
    clock: &Arc<FixedClock>,
    s: &Shift,
    missing: i64,
    cashier: String,
    changes: &mut ChangesTracker,
) -> Result<()> {
    let sid = format!("ELV-TURNO-{}", s.id);
    let sref = s.id.to_string();
    let open_amt = changes
        .money(
            &store.conn,
            "cash_sessions",
            &sref,
            "opening_amount",
            s.initial_money,
        )?
        .unwrap_or(0);
    let start_ms = s
        .started_at
        .as_ref()
        .map(timestamp_ms)
        .unwrap_or(1_680_782_000_000);
    clock.set(start_ms);

    let mut events = vec![NewEvent::new(
        "cash.opened",
        serde_json::to_value(CashOpenedPayload {
            session_id: sid.clone(),
            cashier_id: cashier.clone(),
            initial_cents: Cents(open_amt),
            opened_at: start_ms,
            note: String::new(),
        })
        .map_err(fail)?,
    )];

    if let Some(ref end_ts) = s.ended_at {
        let end_ms = timestamp_ms(end_ts);
        let close_amt = changes
            .money(
                &store.conn,
                "cash_sessions",
                &sref,
                "expected_amount",
                s.closing_cash,
            )?
            .unwrap_or(0);
        clock.set(end_ms);
        events.push(make_closed_event(
            &sid, &cashier, end_ms, missing, close_amt,
        )?);
    }
    store.emit_batch(None, events)?;
    Ok(())
}

fn make_closed_event(
    sid: &str,
    cashier: &str,
    end_ms: i64,
    missing: i64,
    close_amt: i64,
) -> Result<NewEvent> {
    let note = if missing > 0 {
        "Migrado de Eleventa. Cierre sin conteo.".into()
    } else {
        "Migrado de Eleventa.".into()
    };
    Ok(NewEvent::new(
        "cash.closed",
        serde_json::to_value(CashClosedPayload {
            session_id: sid.to_string(),
            closed_by: cashier.to_string(),
            closed_at: end_ms,
            declared_cents: Some(Cents(0)),
            expected_cents: Cents(close_amt + missing),
            difference_cents: Cents(0),
            note,
        })
        .map_err(fail)?,
    ))
}

fn import_cash_moves(
    store: &mut Store,
    clock: &Arc<FixedClock>,
    moves: &[CashMovement],
    changes: &mut ChangesTracker,
) -> Result<()> {
    let mut sorted: Vec<&CashMovement> = moves.iter().collect();
    sorted.sort_by_key(|m| m.id);
    for m in sorted {
        if m.description
            .to_lowercase()
            .starts_with("efectivo faltante")
        {
            continue;
        }
        let when_ms = m
            .when_was
            .as_ref()
            .map(timestamp_ms)
            .unwrap_or(1_680_782_000_000);
        let amt = changes
            .money(
                &store.conn,
                "cash_movements",
                &m.id.to_string(),
                "amount",
                m.amount,
            )?
            .unwrap_or(0)
            .abs();
        clock.set(when_ms);
        let payload = CashMovedPayload {
            move_id: format!("ELV-MOV-{}", m.id),
            session_id: format!("ELV-TURNO-{}", m.shift_id),
            kind: if m.move_type.to_lowercase() == "entrada" {
                "in".into()
            } else {
                "out".into()
            },
            amount_cents: Cents(amt),
            reason: pos_core::text::clean(&m.description),
            authorized_by: None,
        };
        store.emit("cash.moved", serde_json::to_value(&payload).map_err(fail)?)?;
    }
    Ok(())
}

fn import_cash(
    store: &mut Store,
    clock: &Arc<FixedClock>,
    shifts: &[Shift],
    moves: &[CashMovement],
    users: &HashMap<i64, String>,
    changes: &mut ChangesTracker,
) -> Result<()> {
    let faltante = collect_faltantes(moves, changes, &store.conn)?;
    import_shifts(store, clock, shifts, &faltante, users, changes)?;
    import_cash_moves(store, clock, moves, changes)?;
    Ok(())
}

fn import_refunds(store: &mut Store, clock: &Arc<FixedClock>, refunds: &[Refund]) -> Result<()> {
    let mut sorted: Vec<&Refund> = refunds.iter().collect();
    sorted.sort_by_key(|r| r.id);
    for r in sorted {
        let date_ms = r
            .returned_at
            .as_ref()
            .map(timestamp_ms)
            .unwrap_or(1_680_782_000_000);
        clock.set(date_ms);
        let amt = r
            .total_returned
            .and_then(|(m, s)| super::normalize::to_cents(m, s).map(|x| x.value))
            .unwrap_or(0);
        let payload = SaleRefundedPayload {
            sale_id: product_id(r.ticket_id),
            refund_id: format!("ELV-DEV-{}", r.id),
            amount_cents: Cents(amt),
            lines: Vec::new(),
            method: "efectivo".into(),
            note: Some("Migrada de Eleventa sin detalle de líneas.".into()),
            credit_cents: None,
            cash_cents: Some(Cents(amt)),
            reason_code: Some("otro".into()),
        };
        store.emit(
            EventKind::SaleRefunded.as_str(),
            serde_json::to_value(&payload).map_err(fail)?,
        )?;
    }
    Ok(())
}

fn save_generators(conn: &Connection, db: &FdbFile) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS legacy_generators (
            name TEXT PRIMARY KEY,
            value INTEGER NOT NULL,
            system INTEGER NOT NULL
        );",
    )
    .map_err(fail)?;
    for g in db.generators().map_err(fail)? {
        conn.execute(
            "INSERT OR REPLACE INTO legacy_generators (name, value, system) VALUES (?1, ?2, ?3)",
            rusqlite::params![g.name, g.value, g.system as i64],
        )
        .map_err(fail)?;
    }
    Ok(())
}
