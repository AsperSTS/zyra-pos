//! Semáforo de conexión y avisos de cambios para el usuario.
//!
//! El semáforo muestra un estado fijo (`LinkInfo`). Los avisos son mensajes
//! breves que describen qué cambió y en qué equipo, para que los demás
//! equipos sepan lo que pasa en tiempo real.

use pos_core::{now_ms, Event};
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::json;
use tauri::Emitter;

use crate::AppState;

/// Estados de conexión. Cada uno tiene color, icono y movimiento en la interfaz.
/// - neutros (sin alarma): `unpaired`, `offline`, `away`, `new_device`
/// - en curso: `searching`, `pairing`, `connecting`, `syncing`, `pending`
/// - correcto: `connected`
/// - error real (el equipo responde a la red pero no contesta, o rechaza datos):
///   `conn_error`, `sync_error`, `revoked`
#[cfg_attr(not(test), allow(dead_code))]
pub const LINK_STATES: [&str; 13] = [
    "unpaired",
    "offline",
    "away",
    "new_device",
    "searching",
    "pairing",
    "connecting",
    "syncing",
    "connected",
    "pending",
    "conn_error",
    "sync_error",
    "revoked",
];

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LinkInfo {
    pub state: &'static str,
    pub detail: String,
}

/// Cambia el semáforo y lo comunica a la interfaz.
pub fn set_link(state: &AppState, link: &'static str, detail: &str) {
    {
        let mut current = state.link.lock().unwrap();
        *current = LinkInfo {
            state: link,
            detail: detail.to_string(),
        };
    }
    if let Some(app) = state.app.get() {
        let _ = app.emit("link-status", json!({"state": link, "detail": detail}));
    }
}

/// Nombre de un equipo emparejado, o un texto genérico si no se conoce.
pub fn peer_name_of(state: &AppState, device_id: &str) -> String {
    let Ok(store) = state.store.lock() else {
        return "El otro equipo".to_string();
    };
    store
        .conn
        .query_row(
            "SELECT name FROM peers WHERE device_id = ?1",
            [device_id],
            |row| row.get::<_, String>(0),
        )
        .unwrap_or_else(|_| "El otro equipo".to_string())
}

pub fn current(state: &AppState) -> LinkInfo {
    state.link.lock().unwrap().clone()
}

#[derive(Clone, Debug, Serialize)]
pub struct Activity {
    /// Tipo de cambio: `inventory`, `sale`, `customer`, `cash`, `name`,
    /// `batch`, `sync` o `error`. La interfaz elige el icono con esto.
    pub kind: &'static str,
    /// `ok`, `info`, `warn` o `error`.
    pub tone: &'static str,
    pub title: String,
    pub detail: String,
    pub at: i64,
}

/// Solo avisa en pantalla lo que afecta al negocio o es un error grave. Lo
/// rutinario se ve en el semáforo y no genera popups.
pub fn is_important(kind: &str, tone: &str) -> bool {
    tone == "error"
        || matches!(
            kind,
            "sale" | "inventory" | "cash" | "payment" | "loan" | "batch"
        )
}

pub fn notify(state: &AppState, kind: &'static str, tone: &'static str, title: &str, detail: &str) {
    if !is_important(kind, tone) {
        return;
    }
    let item = Activity {
        kind,
        tone,
        title: title.to_string(),
        detail: detail.to_string(),
        at: now_ms(),
    };
    if let Some(app) = state.app.get() {
        let _ = app.emit("activity", item.clone());
        #[cfg(desktop)]
        os_notify(app, &item);
    }
}

/// Notificación del sistema (Mac, Windows, Linux). Solo si la ventana no tiene
/// el foco: si la app está a la vista, el popup interno ya lo muestra.
#[cfg(desktop)]
fn os_notify(app: &tauri::AppHandle, item: &Activity) {
    use tauri::Manager;
    use tauri_plugin_notification::NotificationExt;
    let focused = app
        .get_webview_window("main")
        .and_then(|window| window.is_focused().ok())
        .unwrap_or(false);
    if focused {
        return;
    }
    let _ = app
        .notification()
        .builder()
        .title(&item.title)
        .body(&item.detail)
        .show();
}

pub fn money(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.abs();
    format!("{sign}${}.{:02}", abs / 100, abs % 100)
}

/// Nombre legible de un equipo: el propio o el guardado en `peers`.
pub fn device_label(conn: &Connection, device_id: &str, own_id: &str, own_name: &str) -> String {
    if device_id == own_id {
        return own_name.to_string();
    }
    conn.query_row(
        "SELECT name FROM peers WHERE device_id = ?1",
        [device_id],
        |row| row.get::<_, String>(0),
    )
    .unwrap_or_else(|_| "otro equipo".to_string())
}

/// Describe un evento para el usuario. `None` si no es un cambio visible.
pub fn describe(conn: &Connection, event: &Event) -> Option<(&'static str, String)> {
    let payload = &event.payload;
    match event.kind.as_str() {
        "product.upsert" => {
            let name = payload["product"]["name"].as_str().unwrap_or("producto");
            Some(("catalog", format!("Producto guardado: {name}")))
        }
        "stock.received" => {
            let product_id = payload["product_id"].as_str().unwrap_or_default();
            let name: String = conn
                .query_row(
                    "SELECT name FROM products WHERE id = ?1",
                    [product_id],
                    |row| row.get(0),
                )
                .unwrap_or_else(|_| "producto".to_string());
            let units = payload["delta_milli"].as_i64().unwrap_or(0) as f64 / 1000.0;
            let delta = if units.fract() == 0.0 {
                format!("{:+}", units as i64)
            } else {
                format!("{units:+.3}")
            };
            Some(("inventory", format!("Inventario: {name} {delta}")))
        }
        "sale.completed" => {
            let folio = payload["sale"]["folio"].as_str().unwrap_or("nueva");
            let total = payload["sale"]["total_cents"].as_i64().unwrap_or(0);
            Some(("sale", format!("Venta {folio} · {}", money(total))))
        }
        "sale.cancelled" => Some(("sale", "Venta cancelada".to_string())),
        "customer.upsert" => {
            let name = payload["customer"]["name"].as_str().unwrap_or("cliente");
            Some(("catalog", format!("Cliente guardado: {name}")))
        }
        "payment.received" => Some(("payment", "Abono recibido".to_string())),
        "cash.opened" => Some(("cash", "Caja abierta".to_string())),
        "cash.closed" => Some(("cash", "Caja cerrada".to_string())),
        "cash.moved" => Some(("cash", "Movimiento de caja".to_string())),
        "expense.recorded" => Some(("cash", "Gasto registrado".to_string())),
        "loan.granted" => {
            let customer: String = conn
                .query_row(
                    "SELECT name FROM customers WHERE id = ?1",
                    [payload["customer_id"].as_str().unwrap_or_default()],
                    |row| row.get(0),
                )
                .unwrap_or_else(|_| "cliente".to_string());
            let amount = payload["amount_cents"].as_i64().unwrap_or(0);
            Some(("loan", format!("Préstamo a {customer} · {}", money(amount))))
        }
        "loan.payment" => {
            let amount = payload["amount_cents"].as_i64().unwrap_or(0);
            Some(("payment", format!("Abono a préstamo · {}", money(amount))))
        }
        _ => None,
    }
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "inventory" => "inventario",
        "sale" => "ventas",
        "customer" => "clientes",
        "cash" => "caja",
        "payment" => "abonos",
        "loan" => "préstamos",
        _ => "otros",
    }
}

/// Avisa de los eventos que acaban de llegar de otro equipo. Hasta tres se
/// muestran uno por uno; más de tres se resumen en un solo aviso.
pub fn announce_applied(
    state: &AppState,
    conn: &Connection,
    own_id: &str,
    own_name: &str,
    events: &[Event],
) {
    // Agrupa por equipo de origen, en el orden en que llegaron.
    let mut groups: Vec<(String, Vec<(&'static str, String)>)> = Vec::new();
    for event in events {
        let Some(item) = describe(conn, event) else {
            continue;
        };
        if !is_important(item.0, "info") {
            continue;
        }
        match groups
            .iter_mut()
            .find(|(device, _)| *device == event.device_id)
        {
            Some((_, items)) => items.push(item),
            None => groups.push((event.device_id.clone(), vec![item])),
        }
    }

    for (device_id, items) in groups {
        let source = device_label(conn, &device_id, own_id, own_name);
        if items.len() <= 3 {
            for (kind, text) in items {
                notify(state, kind, "info", &text, &format!("desde {source}"));
            }
            continue;
        }
        let mut counts: Vec<(&'static str, usize)> = Vec::new();
        for (kind, _) in &items {
            match counts.iter_mut().find(|(k, _)| k == kind) {
                Some((_, n)) => *n += 1,
                None => counts.push((kind, 1)),
            }
        }
        let breakdown = counts
            .iter()
            .map(|(kind, n)| format!("{n} {}", kind_label(kind)))
            .collect::<Vec<_>>()
            .join(" · ");
        notify(
            state,
            "batch",
            "info",
            &format!("{} cambios importantes de {source}", items.len()),
            &breakdown,
        );
    }
}

/// Guarda hasta qué número de evento propio confirmó el otro equipo.
pub fn mark_acked(conn: &Connection, device_id: &str, seq: i64) {
    let _ = conn.execute(
        "UPDATE peers SET acked_seq = ?2 WHERE device_id = ?1",
        params![device_id, seq],
    );
}

/// Cambios propios que el otro equipo todavía no tiene.
pub fn pending_for(conn: &Connection, device_id: &str, own_id: &str) -> i64 {
    let acked: i64 = conn
        .query_row(
            "SELECT acked_seq FROM peers WHERE device_id = ?1",
            [device_id],
            |row| row.get(0),
        )
        .unwrap_or(0);
    let own_seq: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(seq), 0) FROM events WHERE device_id = ?1",
            [own_id],
            |row| row.get(0),
        )
        .unwrap_or(0);
    (own_seq - acked).max(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_formats_cents() {
        assert_eq!(money(12050), "$120.50");
        assert_eq!(money(5), "$0.05");
        assert_eq!(money(-300), "-$3.00");
    }

    #[test]
    fn every_state_has_a_known_name() {
        assert!(LINK_STATES.contains(&"connected"));
        assert!(LINK_STATES.contains(&"revoked"));
        assert!(LINK_STATES.contains(&"offline"));
        assert_eq!(LINK_STATES.len(), 13);
    }
}
