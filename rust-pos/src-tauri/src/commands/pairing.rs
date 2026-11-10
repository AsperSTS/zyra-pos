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

/// Lee el código de emparejamiento: versión 2 y secreto de 32 bytes.
fn parse_pair_code(text: &str) -> Result<(PairCode, [u8; 32]), String> {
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
    Ok((code, token))
}

/// Comprueba que quien respondió es el equipo del código y que sabe el secreto; devuelve su id y nombre.
fn verify_host_response(
    response: &Value,
    code: &PairCode,
    token: &[u8; 32],
    our_id: &str,
) -> Result<(String, String), String> {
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
    if !security::verify_hex_proof(&security::pair_ack_proof(token, our_id, &host_id), ack) {
        return Err("La respuesta no se pudo verificar. Vuelve a generar el código.".to_string());
    }
    let name = response
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(&code.name)
        .to_string();
    Ok((host_id, name))
}

pub(crate) fn pair_blocking(state: &AppState, text: &str) -> Result<Value, String> {
    let (code, token) = parse_pair_code(text)?;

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

    let (host_id, name) = verify_host_response(&response, &code, &token, &our_id)?;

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
    let actor = current_actor(&state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(ops::revoke_device(
        &actor, &mut store, &device_id, &reason,
    )?))
}

#[tauri::command]
pub(crate) fn list_quarantine(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    require_permission(&state, pos_core::Permission::Configuracion)?;
    let store = state.store.lock().map_err(|e| e.to_string())?;
    let list = pos_core::queries::devices::list_quarantine(&store.conn, None)
        .map_err(|e| e.to_string())?;
    serde_json::to_value(list).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn resolve_quarantine(
    state: State<'_, Arc<AppState>>,
    quarantine_id: String,
    accept: bool,
    note: String,
) -> Result<Value, String> {
    do_resolve_quarantine(&state, &quarantine_id, accept, &note)
}

fn do_resolve_quarantine(
    state: &AppState,
    quarantine_id: &str,
    accept: bool,
    note: &str,
) -> Result<Value, String> {
    let actor = current_actor(state)?;
    let mut store = state.store.lock().map_err(|e| e.to_string())?;
    Ok(json!(ops::resolve_quarantine(
        &actor,
        &mut store,
        quarantine_id,
        accept,
        note
    )?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codigo() -> PairCode {
        PairCode {
            v: 2,
            id: "HOST".into(),
            name: "Caja 1".into(),
            ip: "192.168.1.5".into(),
            port: 7777,
            t: String::new(),
        }
    }

    #[test]
    fn respuesta_del_equipo_correcto_con_prueba_valida_se_acepta() {
        let token = [7u8; 32];
        let respuesta = json!({
            "device_id": "HOST",
            "name": "Caja del frente",
            "proof": security::pair_ack_proof(&token, "YO", "HOST"),
        });
        let (id, nombre) = verify_host_response(&respuesta, &codigo(), &token, "YO").unwrap();
        assert_eq!((id.as_str(), nombre.as_str()), ("HOST", "Caja del frente"));
    }

    #[test]
    fn respuesta_sin_nombre_usa_el_del_codigo() {
        let token = [7u8; 32];
        let respuesta =
            json!({"device_id": "HOST", "proof": security::pair_ack_proof(&token, "YO", "HOST")});
        let (_, nombre) = verify_host_response(&respuesta, &codigo(), &token, "YO").unwrap();
        assert_eq!(nombre, "Caja 1");
    }

    #[test]
    fn respuesta_de_otro_equipo_o_con_prueba_falsa_se_rechaza() {
        let token = [7u8; 32];
        let otro =
            json!({"device_id": "OTRO", "proof": security::pair_ack_proof(&token, "YO", "OTRO")});
        assert_eq!(
            verify_host_response(&otro, &codigo(), &token, "YO").unwrap_err(),
            "El equipo que respondió no es el del código."
        );
        let falsa = json!({"device_id": "HOST", "proof": "00"});
        assert!(verify_host_response(&falsa, &codigo(), &token, "YO")
            .unwrap_err()
            .contains("no se pudo verificar"));
        let muda = json!({});
        assert!(verify_host_response(&muda, &codigo(), &token, "YO")
            .unwrap_err()
            .contains("no respondió como Zyra"));
    }

    #[test]
    fn texto_que_no_es_un_codigo_se_rechaza() {
        assert!(parse_pair_code("hola").is_err());
    }
}
