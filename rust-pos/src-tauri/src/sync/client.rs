//! Cliente de sincronización LAN cifrado y autenticado (T1.11, B17, R76, R77).
//!
//! Realiza sincronización bidireccional completa por páginas de 1 000 eventos,
//! garantizando transaccionalidad por página, confirmación de acuse (`mark_acked`)
//! y modo apagón tras 3 fallos consecutivos de conexión.

use pos_core::{now_ms, Event};
use rusqlite::params;
use serde_json::{json, Value};

use super::transport::{http_client, secure_call, CallError};
use crate::link;
use crate::security;
use crate::state::{lock, AppState};

pub fn pending_changes(state: &AppState, device_id: &str) -> i64 {
    let Ok(store) = state.store.lock() else {
        return 0;
    };
    let our_id = store.device_id.clone();
    link::pending_for(&store.conn, device_id, &our_id)
}

pub fn peer_name(state: &AppState, device_id: &str) -> String {
    let Ok(store) = state.store.lock() else {
        return "el otro equipo".to_string();
    };
    store
        .conn
        .query_row(
            "SELECT name FROM peers WHERE device_id = ?1",
            [device_id],
            |row| row.get::<_, String>(0),
        )
        .unwrap_or_else(|_| "el otro equipo".to_string())
}

pub fn run_sync(state: &AppState, device_id: &str) -> Result<Value, String> {
    let name = peer_name(state, device_id);
    link::set_link(state, "connecting", &format!("Conectando con {name}"));
    match sync_peer_blocking(state, device_id) {
        Ok(result) => {
            lock(&state.online).insert(device_id.to_string());
            lock(&state.sync_failures).remove(device_id);
            // La pantalla solo se recarga si llegó algo: una sincronización que solo envía
            // (cada venta local dispara una) no cambia lo que este equipo muestra.
            if result.get("received").and_then(Value::as_u64).unwrap_or(0) > 0 {
                crate::state::notify_data_changed(state);
            }
            link::set_link(state, "connected", &format!("Conectado con {name}"));
            Ok(result)
        }
        Err(CallError::Unreachable(error)) => handle_unreachable(state, device_id, &name, &error),
        Err(CallError::Revoked) => {
            link::set_link(state, "revoked", &format!("Vuelve a emparejar con {name}"));
            link::notify(
                state,
                "error",
                "error",
                &format!("{name} ya no reconoce este equipo"),
                "Empareja de nuevo desde Ajustes",
            );
            Err(format!("{name} ya no reconoce este emparejamiento."))
        }
        Err(CallError::Failed(error)) => {
            link::set_link(
                state,
                "sync_error",
                &format!("Error al sincronizar con {name}"),
            );
            link::notify(
                state,
                "error",
                "error",
                &format!("Error de sincronización con {name}"),
                &error,
            );
            Err(format!("Error de sincronización con {name}: {error}"))
        }
    }
}

fn handle_unreachable(
    state: &AppState,
    device_id: &str,
    name: &str,
    error: &str,
) -> Result<Value, String> {
    eprintln!("Zyra sync {name}: sin respuesta ({error})");
    let mut failures = lock(&state.sync_failures);
    let count = failures.entry(device_id.to_string()).or_insert(0);
    *count += 1;
    let current_failures = *count;
    drop(failures);

    let pending = pending_changes(state, device_id);
    let pending_text = if pending > 0 {
        format!("{pending} cambios guardados esperando envío")
    } else {
        "Sin cambios pendientes".to_string()
    };

    if current_failures >= 3 {
        // R77: Modo apagón tras 3 fallos consecutivos
        link::set_link(
            state,
            "apagon",
            &format!("Modo apagón: {name} no responde tras {current_failures} intentos"),
        );
        link::notify(
            state,
            "apagon",
            "warn",
            &format!("Modo apagón activo con {name}"),
            &format!("{pending_text}. Reintento automático cada 60 s"),
        );
    } else if local_ip_address::local_ip().is_err() {
        link::set_link(state, "offline", "Sin WiFi. Los cambios se guardan aquí");
    } else if lock(&state.online).contains(device_id) {
        link::set_link(
            state,
            "conn_error",
            &format!("{name} está en la red pero no responde"),
        );
        link::notify(
            state,
            "error",
            "error",
            &format!("Error de conexión con {name}"),
            &pending_text,
        );
    } else {
        link::set_link(state, "away", &format!("{name} está fuera de línea"));
    }
    Err(format!("No se pudo conectar con {name}."))
}

pub fn sync_peer_blocking(state: &AppState, device_id: &str) -> Result<Value, CallError> {
    let (address, name, key, our_id, our_name) = load_peer_info(state, device_id)?;
    let base = format!("http://{address}");
    let client = http_client()?;

    let remote = secure_call(
        &client,
        &base,
        "/v2/state",
        &key,
        &our_id,
        &json!({"name": our_name}),
    )?;
    let peer_name = update_peer_name_if_changed(state, device_id, &remote, &name)?;
    link::set_link(state, "syncing", &format!("Sincronizando con {peer_name}"));

    let heads = remote
        .get("heads")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let received = pull_all_remote_events(state, &client, &base, &key, &our_id, &our_name, &heads)?;
    let sent = push_all_local_events(state, &client, &base, &key, &our_id, device_id, &heads)?;

    let summary = format!("recibidos {received}, enviados {sent}");
    record_sync_result(state, device_id, &peer_name, &summary)?;

    if received + sent as usize > 0 {
        link::notify(
            state,
            "sync",
            "ok",
            &format!("Sincronización completa con {peer_name}"),
            &format!("recibidos {received} · enviados {sent}"),
        );
    }

    Ok(json!({
        "device_id": device_id,
        "name": peer_name,
        "received": received,
        "sent": sent,
        "summary": summary,
    }))
}

fn load_peer_info(
    state: &AppState,
    device_id: &str,
) -> Result<(String, String, [u8; 32], String, String), CallError> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    // R62: El cliente no intenta sincronizar con un equipo revocado
    let is_revoked: bool = store
        .conn
        .query_row(
            "SELECT 1 FROM device_revocations WHERE device_id = ?1",
            params![device_id],
            |_| Ok(true),
        )
        .unwrap_or(false);
    if is_revoked {
        return Err(CallError::Revoked);
    }

    let (address, name, secret): (String, String, String) = store
        .conn
        .query_row(
            "SELECT address, name, secret FROM peers WHERE device_id = ?1 AND secret != ''",
            [device_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(|_| "Ese equipo ya no está emparejado.".to_string())?;
    let key = security::decode_key(&secret)
        .ok_or_else(|| "La clave del equipo está dañada. Empareja de nuevo.".to_string())?;
    Ok((
        address,
        name,
        key,
        store.device_id.clone(),
        store.device_name.clone(),
    ))
}

fn update_peer_name_if_changed(
    state: &AppState,
    device_id: &str,
    remote: &Value,
    name: &str,
) -> Result<String, CallError> {
    let peer_name = remote
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(name)
        .to_string();
    if peer_name != name {
        let store = state.store.lock().map_err(|e| e.to_string())?;
        link::notify(
            state,
            "name",
            "info",
            &format!("{name} cambió su nombre a {peer_name}"),
            "",
        );
        let _ = store.conn.execute(
            "UPDATE peers SET name = ?2 WHERE device_id = ?1",
            params![device_id, peer_name],
        );
    }
    Ok(peer_name)
}

fn pull_all_remote_events(
    state: &AppState,
    client: &reqwest::blocking::Client,
    base: &str,
    key: &[u8; 32],
    our_id: &str,
    our_name: &str,
    heads: &[Value],
) -> Result<usize, CallError> {
    let mut received = 0usize;
    for head in heads {
        let device = match head.get("device_id").and_then(Value::as_str) {
            Some(v) if !v.is_empty() => v.to_string(),
            _ => continue,
        };
        let remote_seq = head.get("seq").and_then(Value::as_i64).unwrap_or(0);
        // T1.11 paso 1: Repetir pull mientras el otro equipo tenga más (seq remoto > local) en páginas de 1 000
        loop {
            let local_seq = {
                let store = state.store.lock().map_err(|e| e.to_string())?;
                store.max_seq_for(&device).map_err(|e| e.to_string())?
            };
            if local_seq >= remote_seq {
                break;
            }
            let resp = secure_call(
                client,
                base,
                "/v2/events/pull",
                key,
                our_id,
                &json!({"device": device, "after": local_seq, "limit": 1000}),
            )?;
            let events: Vec<Event> = serde_json::from_value(resp).map_err(|e| e.to_string())?;
            if events.is_empty() {
                break;
            }
            let mut store = state.store.lock().map_err(|e| e.to_string())?;
            let applied = store.import_applied(&events).map_err(|e| e.to_string())?;
            link::announce_applied(state, &store.conn, our_id, our_name, &applied);
            received += applied.len();
        }
    }
    Ok(received)
}

fn push_all_local_events(
    state: &AppState,
    client: &reqwest::blocking::Client,
    base: &str,
    key: &[u8; 32],
    our_id: &str,
    device_id: &str,
    heads: &[Value],
) -> Result<i64, CallError> {
    let mut peer_seq = heads
        .iter()
        .find(|h| h.get("device_id").and_then(Value::as_str) == Some(our_id))
        .and_then(|h| h.get("seq").and_then(Value::as_i64))
        .unwrap_or(0);

    let our_max = {
        let store = state.store.lock().map_err(|e| e.to_string())?;
        store.max_seq_for(our_id).map_err(|e| e.to_string())?
    };

    let mut sent = 0i64;
    // T1.11 paso 2: Repetir push en páginas de 1 000 hasta enviar todo.
    // T1.11 paso 3: mark_acked con el último seq realmente aceptado en cada página (R76).
    while peer_seq < our_max {
        let events = {
            let store = state.store.lock().map_err(|e| e.to_string())?;
            store
                .export_since(Some(our_id), peer_seq, 1000)
                .map_err(|e| e.to_string())?
        };
        if events.is_empty() {
            break;
        }
        let batch_max_seq = events.iter().map(|e| e.seq).max().unwrap_or(peer_seq);
        let resp = secure_call(
            client,
            base,
            "/v2/events/push",
            key,
            our_id,
            &serde_json::to_value(&events).map_err(|e| e.to_string())?,
        )?;
        let accepted = resp.get("accepted").and_then(Value::as_i64).unwrap_or(0);
        sent += accepted;
        peer_seq = batch_max_seq;

        // R76: confirmar acuse atómicamente por página
        let store = state.store.lock().map_err(|e| e.to_string())?;
        link::mark_acked(&store.conn, device_id, peer_seq);
    }
    Ok(sent)
}

fn record_sync_result(
    state: &AppState,
    device_id: &str,
    peer_name: &str,
    summary: &str,
) -> Result<(), CallError> {
    let store = state.store.lock().map_err(|e| e.to_string())?;
    store
        .conn
        .execute(
            "UPDATE peers SET name = ?2, last_seen = ?3, last_result = ?4 WHERE device_id = ?1",
            params![device_id, peer_name, now_ms(), summary],
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}
