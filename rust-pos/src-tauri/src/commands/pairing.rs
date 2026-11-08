//! Comandos de pairing.

use super::prelude::*;
use super::require_permission;

#[derive(Debug, Deserialize)]
pub(crate) struct PairInput {
    code: String,
}

/// Contenido del QR. Lo genera `start_pairing` y lo lee `pair_with`.
#[derive(Debug, Deserialize)]
pub(crate) struct PairCode {
    v: u32,
    id: String,
    name: String,
    ip: String,
    port: u16,
    t: String,
}

/// Abre una ventana de emparejamiento de 5 minutos y devuelve el QR.
#[tauri::command]
pub(crate) fn start_pairing(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    require_permission(&state, pos_core::Permission::Configuracion)?;
    let ip = local_ip_address::local_ip()
        .map_err(|_| "No se encontró la IP de este equipo en la WiFi.".to_string())?;
    pair_code_for(state.inner(), &ip.to_string())
}

/// Arma el QR para una IP concreta. Separado del comando para poder probarlo.
pub(crate) fn pair_code_for(state: &AppState, ip: &str) -> Result<Value, String> {
    let token = server::open_pairing(state);
    let (id, name) = {
        let store = state.store.lock().map_err(|e| e.to_string())?;
        (store.device_id.clone(), store.device_name.clone())
    };
    let code = json!({
        "v": 2,
        "id": id,
        "name": name,
        "ip": ip,
        "port": state.port,
        "t": URL_SAFE_NO_PAD.encode(token),
    });
    let text = security::encode_pair_payload(&code.to_string());
    let qr = qrcode::QrCode::new(text.as_bytes()).map_err(|e| e.to_string())?;
    let svg = qr
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(240, 240)
        .build();
    Ok(json!({
        "svg": svg,
        "code": text,
        "expires_in_ms": security::PAIR_TTL_MS,
    }))
}

/// Empareja con el equipo que mostró el QR. Se llama desde el escáner o al
/// pegar el código.
#[tauri::command]
pub(crate) async fn pair_with(
    state: State<'_, Arc<AppState>>,
    input: PairInput,
) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || pair_blocking(&state, &input.code))
        .await
        .map_err(|e| e.to_string())?
}

pub(crate) fn pair_blocking(state: &AppState, text: &str) -> Result<Value, String> {
    let body = security::decode_pair_payload(text)?;
    let code: PairCode =
        serde_json::from_str(&body).map_err(|_| "El código está dañado.".to_string())?;
    if code.v != 2 {
        return Err("Ese código es de otra versión de Zyra.".to_string());
    }
    let token: [u8; 32] = URL_SAFE_NO_PAD
        .decode(&code.t)
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or("El código está dañado.".to_string())?;

    let (our_id, our_name) = {
        let store = state.store.lock().map_err(|e| e.to_string())?;
        (store.device_id.clone(), store.device_name.clone())
    };
    let address = format!("{}:{}", code.ip, code.port);
    let base = format!("http://{address}");
    let proof = security::pair_request_proof(&token, &our_id, &code.id);

    let client = http_client()?;
    let response = client
        .post(format!("{base}/pair"))
        .json(&json!({
            "device_id": our_id,
            "name": our_name,
            "port": state.port,
            "proof": proof,
        }))
        .send()
        .map_err(|e| {
            format!("No se pudo conectar con {address}. ¿Están en la misma WiFi? ({e})")
        })?;
    if response.status() == reqwest::StatusCode::FORBIDDEN {
        return Err(
            "El código venció o ya se usó. Genera uno nuevo en el otro equipo.".to_string(),
        );
    }
    let response: Value = response
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .map_err(|e| e.to_string())?;

    let host_id = response
        .get("device_id")
        .and_then(Value::as_str)
        .ok_or("El equipo no respondió como Zyra.".to_string())?
        .to_string();
    if host_id != code.id {
        return Err("El equipo que respondió no es el del código.".to_string());
    }
    let ack = response
        .get("proof")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !security::verify_hex_proof(&security::pair_ack_proof(&token, &our_id, &host_id), ack) {
        return Err("La respuesta no se pudo verificar. Vuelve a generar el código.".to_string());
    }
    let name = response
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(&code.name)
        .to_string();

    let key = security::derive_session_key(&token, &our_id, &host_id)?;
    {
        let store = state.store.lock().map_err(|e| e.to_string())?;
        upsert_peer(
            &store.conn,
            &host_id,
            &name,
            &address,
            &security::encode_key(&key),
            now_ms(),
        )
        .map_err(|e| e.to_string())?;
    }
    // Sincroniza ya, sin esperar al siguiente cambio.
    let _ = state.trigger.send(SyncTrigger::Seen {
        device_id: host_id.clone(),
        address: address.clone(),
    });
    Ok(json!({"device_id": host_id, "name": name, "address": address}))
}

#[tauri::command]
pub(crate) fn remove_peer(
    state: State<'_, Arc<AppState>>,
    device_id: String,
) -> Result<Value, String> {
    require_permission(&state, pos_core::Permission::Configuracion)?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    let removed = store
        .conn
        .execute("DELETE FROM peers WHERE device_id = ?1", [device_id])
        .map_err(|e| e.to_string())?;
    Ok(json!({"removed": removed}))
}

#[tauri::command]
pub(crate) fn revoke_device(
    state: State<'_, Arc<AppState>>,
    device_id: String,
    reason: String,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(ops::revoke_device(
        &current_actor(&state)?,
        &mut store,
        &device_id,
        &reason,
    )?))
}

#[tauri::command]
pub(crate) fn list_quarantine(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    require_permission(&state, pos_core::Permission::Configuracion)?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    let mut stmt = store
        .conn
        .prepare("SELECT quarantine_id, device_id, reason, quarantined_at, status, resolution_note FROM quarantine ORDER BY quarantined_at DESC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "quarantine_id": r.get::<_, String>(0)?,
                "device_id": r.get::<_, String>(1)?,
                "reason": r.get::<_, String>(2)?,
                "quarantined_at": r.get::<_, i64>(3)?,
                "status": r.get::<_, String>(4)?,
                "resolution_note": r.get::<_, Option<String>>(5)?,
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(json!(out))
}

#[tauri::command]
pub(crate) fn resolve_quarantine(
    state: State<'_, Arc<AppState>>,
    quarantine_id: String,
    accept: bool,
    note: String,
) -> Result<Value, String> {
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(ops::resolve_quarantine(
        &current_actor(&state)?,
        &mut store,
        &quarantine_id,
        accept,
        &note,
    )?))
}
