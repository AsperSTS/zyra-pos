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

#[test]
fn impresion_tcp_a_ip_inalcanzable_no_bloquea_consultas_ni_cobro_en_paralelo() {
    let mut store = Store::open_memory("Tienda-Print-Test").unwrap();
    seed::seed_demo(&mut store).unwrap();
    let (tx, _rx) = mpsc::channel();
    let state = Arc::new(AppState {
        store: Mutex::new(store),
        data_dir: PathBuf::new(),
        port: 0,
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
    let actor = Actor::system();

    // 1. Configurar impresora con IP inalcanzable (RFC 5737 TEST-NET-1)
    let settings = crate::printer::PrinterSettings {
        enabled: true,
        connection_type: "network".to_string(),
        ip: "192.0.2.1".to_string(),
        port: 9100,
        paper_width: pos_print::PaperWidth::Width80mm,
        open_drawer_on_sale: false,
        auto_print_on_sale: false,
    };
    {
        let mut store = lock(&state.store);
        crate::printer::save_printer_settings_in_db(&actor, &mut store, &settings).unwrap();
    }

    // 2. Crear una venta para imprimir con el precio de catálogo (R19)
    let (sale_id, prod_id, unit_price) = {
        let mut store = lock(&state.store);
        let prods = pos_core::queries::catalog::list_products(&store.conn, "", false, 1).unwrap();
        let prod_id = prods[0]["id"].as_str().unwrap().to_string();
        let unit_price = prods[0]["price_cents"].as_i64().unwrap();
        let input = pos_core::ops::SaleInput {
            items: vec![pos_core::ops::SaleItemInput {
                product_id: Some(prod_id.clone()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: unit_price,
                discount_cents: None,
                price_override_reason: None,
            }],
            payment_method: pos_core::ops::PAYMENT_CASH.to_string(),
            paid_cents: unit_price,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        };
        let sale = pos_core::ops::create_sale(&actor, &mut store, input).unwrap();
        (
            sale["id"].as_str().unwrap().to_string(),
            prod_id,
            unit_price,
        )
    };

    // 3. Iniciar impresión en hilo secundario simulando comando tauri print_sale_ticket
    let state_clone = state.clone();
    let sale_id_clone = sale_id.clone();
    let print_handle = std::thread::spawn(move || {
        let prep = {
            let store = state_clone.store.lock().unwrap();
            crate::printer::prepare_sale_ticket(&store.conn, &sale_id_clone).unwrap()
        };
        crate::printer::send_prepared_ticket(prep)
    });

    // Pequeño descanso para asegurar que el hilo de impresión ya soltó el lock y está en TCP connect
    std::thread::sleep(Duration::from_millis(50));

    // 4. Medir tiempo de consultas concurrentes de catálogo mientras la impresión está pegada al socket
    let start_query = std::time::Instant::now();
    {
        let store = state.store.lock().unwrap();
        let products =
            pos_core::queries::catalog::list_products(&store.conn, "", false, 10).unwrap();
        assert!(!products.is_empty());
    }
    let query_duration = start_query.elapsed();
    assert!(
        query_duration < Duration::from_millis(500),
        "list_products tardó {:?}, lo cual indica que la impresión bloqueó el lock de SQLite",
        query_duration
    );

    // 5. Medir tiempo de creación de cobro en concurrencia
    let start_sale = std::time::Instant::now();
    {
        let mut store = state.store.lock().unwrap();
        let input = pos_core::ops::SaleInput {
            items: vec![pos_core::ops::SaleItemInput {
                product_id: Some(prod_id),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: unit_price,
                discount_cents: None,
                price_override_reason: None,
            }],
            payment_method: pos_core::ops::PAYMENT_CASH.to_string(),
            paid_cents: unit_price,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        };
        let sale2 = pos_core::ops::create_sale(&actor, &mut store, input).unwrap();
        assert!(sale2.get("id").is_some());
    }
    let sale_duration = start_sale.elapsed();
    assert!(
        sale_duration < Duration::from_millis(500),
        "create_sale tardó {:?}, lo cual indica que la impresión bloqueó el lock de SQLite",
        sale_duration
    );

    // 6. El hilo de impresión debe terminar (con error de timeout TCP tras ~4s)
    let print_res = print_handle.join().unwrap();
    assert!(print_res.is_err());
}

#[test]
fn todos_los_comandos_tauri_tienen_quince_lineas_o_menos() {
    let commands_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/commands");
    let mut violations = Vec::new();

    for entry in std::fs::read_dir(commands_dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("rs") {
            continue;
        }
        let content = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = content.lines().collect();

        let mut in_cmd = false;
        let mut cmd_name = String::new();
        let mut start_line = 0;
        let mut brace_depth = 0;

        for (i, line) in lines.iter().enumerate() {
            if line.contains("#[tauri::command]") {
                in_cmd = true;
                start_line = i + 1;
                cmd_name.clear();
                brace_depth = 0;
                continue;
            }
            if in_cmd {
                if cmd_name.is_empty() && line.contains("fn ") {
                    if let Some(pos) = line.find("fn ") {
                        let after_fn = &line[pos + 3..];
                        let name: String = after_fn
                            .chars()
                            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                            .collect();
                        cmd_name = name;
                    }
                }
                brace_depth += line.matches('{').count() as i32;
                brace_depth -= line.matches('}').count() as i32;
                if brace_depth == 0 && (!cmd_name.is_empty() || line.contains("fn ")) {
                    let has_open_brace = lines[start_line - 1..=i].iter().any(|l| l.contains('{'));
                    if has_open_brace {
                        let len = (i + 1) - start_line + 1;
                        if len > 15 {
                            violations.push(format!(
                                "{}:{}: comando '{}' tiene {} líneas (máximo permitido: 15)",
                                path.file_name().unwrap().to_string_lossy(),
                                start_line,
                                cmd_name,
                                len
                            ));
                        }
                        in_cmd = false;
                    }
                }
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Comandos que exceden 15 líneas:\n{}",
        violations.join("\n")
    );
}
