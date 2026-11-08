//! Pruebas de extremo a extremo. Dos equipos reales (servidores HTTP en localhost): emparejamiento con
//! QR, sincronización cifrada en ambos sentidos, código de un solo uso y
//! revocación.

use crate::commands::pairing::*;
use crate::commands::prelude::*;
use crate::security::ReplayGuard;
use std::sync::OnceLock;

fn make_state(name: &str, port: u16, seed: bool) -> Arc<AppState> {
    let mut store = Store::open_memory(name).unwrap();
    if seed {
        seed::seed_demo(&mut store).unwrap();
    }
    let (tx, _rx) = mpsc::channel();
    let state = Arc::new(AppState {
        store: Mutex::new(store),
        data_dir: PathBuf::new(),
        port,
        pairing: Mutex::new(None),
        replay: Mutex::new(ReplayGuard::default()),
        trigger: tx,
        app: OnceLock::new(),
        link: Mutex::new(link::LinkInfo {
            state: "offline",
            detail: String::new(),
        }),
        online: Mutex::new(Default::default()),
        sync_failures: Mutex::new(Default::default()),
        current_actor: Mutex::new(Some(Actor::system())),
        sensor: OnceLock::new(),
    });
    let served = state.clone();
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(server::serve(served, port));
    });
    state
}

fn wait_for(port: u16) {
    for _ in 0..100 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("el servidor de prueba no arrancó en {port}");
}

fn device_id(state: &AppState) -> String {
    lock(&state.store).device_id.clone()
}

fn secret_for(state: &AppState, other: &str) -> String {
    state
        .store
        .lock()
        .unwrap()
        .conn
        .query_row(
            "SELECT secret FROM peers WHERE device_id = ?1",
            [other],
            |r| r.get(0),
        )
        .unwrap()
}

fn state_hash(state: &AppState) -> String {
    lock(&state.store).state_hash().unwrap()
}

#[test]
fn pair_sync_both_ways_replay_and_revoke() {
    let mac = make_state("Mac", 48101, true);
    let phone = make_state("iPhone", 48102, false);
    wait_for(48101);
    wait_for(48102);
    let (mac_id, phone_id) = (device_id(&mac), device_id(&phone));

    // 1. Emparejar con el QR de la Mac.
    let code = pair_code_for(&mac, "127.0.0.1").unwrap();
    let text = code["code"].as_str().unwrap().to_string();
    let paired = pair_blocking(&phone, &text).unwrap();
    assert_eq!(paired["device_id"], mac_id.as_str());

    // Ambos lados deben tener la misma clave de sesión.
    let key_on_mac = secret_for(&mac, &phone_id);
    assert!(!key_on_mac.is_empty());
    assert_eq!(key_on_mac, secret_for(&phone, &mac_id));

    // 2. El teléfono trae todo el catálogo y el historial de la Mac.
    let pulled = sync_peer_blocking(&phone, &mac_id).unwrap();
    assert!(pulled["received"].as_u64().unwrap() > 0);
    assert_eq!(state_hash(&phone), state_hash(&mac));

    // 3. Un cambio en el teléfono llega a la Mac.
    let product_id: String = phone
        .store
        .lock()
        .unwrap()
        .conn
        .query_row("SELECT id FROM products LIMIT 1", [], |r| r.get(0))
        .unwrap();
    ops::add_stock(
        &current_actor(&phone).unwrap(),
        &mut lock(&phone.store),
        &product_id,
        2000,
        "prueba",
        "desde el teléfono",
    )
    .unwrap();
    let pushed = sync_peer_blocking(&mac, &phone_id).unwrap();
    assert!(pushed["received"].as_u64().unwrap() > 0);
    assert_eq!(state_hash(&phone), state_hash(&mac));

    // 4. Sincronizar otra vez no mueve nada.
    let again = sync_peer_blocking(&phone, &mac_id).unwrap();
    assert_eq!(again["received"], 0);
    assert_eq!(again["sent"], 0);

    // 4b. Un renombrado en el teléfono llega a la Mac en la siguiente sincronización.
    phone
        .store
        .lock()
        .unwrap()
        .set_device_name("iPhone de Caja")
        .unwrap();
    sync_peer_blocking(&phone, &mac_id).unwrap();
    let seen_by_mac: String = mac
        .store
        .lock()
        .unwrap()
        .conn
        .query_row(
            "SELECT name FROM peers WHERE device_id = ?1",
            [&phone_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(seen_by_mac, "iPhone de Caja");

    // 5. El mismo QR no sirve dos veces.
    assert!(pair_blocking(&phone, &text).is_err());

    // 5b. Al irse, el teléfono avisa y la Mac lo marca fuera de línea al instante.
    lock(&mac.online).insert(phone_id.clone());
    let phone_key = security::decode_key(&secret_for(&phone, &mac_id)).unwrap();
    let client = http_client().unwrap();
    secure_call(
        &client,
        "http://127.0.0.1:48101",
        "/v2/bye",
        &phone_key,
        &phone_id,
        &json!({}),
    )
    .unwrap();
    assert!(!lock(&mac.online).contains(&phone_id));
    assert_eq!(link::current(&mac).state, "away");

    // 6. Quitar un equipo en la Mac lo deja fuera: ya no entra con la clave.
    mac.store
        .lock()
        .unwrap()
        .conn
        .execute("DELETE FROM peers WHERE device_id = ?1", [&phone_id])
        .unwrap();
    let blocked = sync_peer_blocking(&phone, &mac_id).unwrap_err();
    assert!(matches!(blocked, CallError::Revoked), "{blocked:?}");
}

#[test]
fn code_from_another_pairing_is_rejected() {
    let mac = make_state("Mac2", 48103, false);
    let tablet = make_state("Tablet", 48104, false);
    wait_for(48103);
    wait_for(48104);
    let _first = pair_code_for(&mac, "127.0.0.1").unwrap();
    // Un QR viejo (token distinto al pendiente) no debe servir.
    let stale = security::encode_pair_payload(
        &json!({"v":2,"id":device_id(&mac),"name":"Mac2","ip":"127.0.0.1","port":48103,
                "t":URL_SAFE_NO_PAD.encode(security::random_bytes::<32>())})
        .to_string(),
    );
    assert!(pair_blocking(&tablet, &stale).is_err());
}

// R76
#[test]
fn sincronizacion_completa_12000_eventos() {
    let mac = make_state("Mac12k", 48105, false);
    let phone = make_state("iPhone12k", 48106, false);
    wait_for(48105);
    wait_for(48106);
    let mac_id = device_id(&mac);

    let code = pair_code_for(&mac, "127.0.0.1").unwrap();
    pair_blocking(&phone, code["code"].as_str().unwrap()).unwrap();

    let events: Vec<_> = (0..12_000)
        .map(|i| pos_core::NewEvent::new("device.renamed", json!({"name": format!("Mac-{i}")})))
        .collect();
    lock(&mac.store).emit_batch(None, events).unwrap();
    assert_eq!(lock(&mac.store).event_count().unwrap(), 12000);

    let start = std::time::Instant::now();
    let result = sync_peer_blocking(&phone, &mac_id).unwrap();
    let duration = start.elapsed();
    println!("12 000 eventos sincronizados en {:?}", duration);

    assert_eq!(result["received"], 12000);
    assert_eq!(state_hash(&phone), state_hash(&mac));
}

// R76, R77
#[test]
fn prueba_de_corte_a_mitad_de_12000_eventos_y_reintento() {
    let mac = make_state("MacCut", 48107, false);
    let phone = make_state("PhoneCut", 48108, false);
    wait_for(48107);
    wait_for(48108);
    let (mac_id, phone_id) = (device_id(&mac), device_id(&phone));

    let code = pair_code_for(&mac, "127.0.0.1").unwrap();
    pair_blocking(&phone, code["code"].as_str().unwrap()).unwrap();

    let events: Vec<_> = (0..12_000)
        .map(|i| pos_core::NewEvent::new("device.renamed", json!({"name": format!("Corte-{i}")})))
        .collect();
    lock(&mac.store).emit_batch(None, events).unwrap();

    let client = http_client().unwrap();
    let key = security::decode_key(&secret_for(&phone, &mac_id)).unwrap();
    for _ in 0..6 {
        let local_seq = lock(&phone.store).max_seq_for(&mac_id).unwrap();
        let resp = secure_call(
            &client,
            "http://127.0.0.1:48107",
            "/v2/events/pull",
            &key,
            &phone_id,
            &json!({"device": mac_id, "after": local_seq, "limit": 1000}),
        )
        .unwrap();
        let batch: Vec<pos_core::Event> = serde_json::from_value(resp).unwrap();
        lock(&phone.store).import_applied(&batch).unwrap();
    }
    assert_eq!(lock(&phone.store).max_seq_for(&mac_id).unwrap(), 6000);

    let result = sync_peer_blocking(&phone, &mac_id).unwrap();
    assert_eq!(result["received"], 6000);
    assert_eq!(lock(&phone.store).event_count().unwrap(), 12000);
    assert_eq!(state_hash(&phone), state_hash(&mac));
}
