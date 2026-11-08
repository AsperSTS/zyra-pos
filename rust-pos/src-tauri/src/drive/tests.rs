//! Pruebas del respaldo en Drive (R73, T7.5). Sin red: Drive se simula en memoria.

use std::cell::RefCell;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use pos_core::auth::{Actor, Role};
use pos_core::backup_crypto::generate_recovery_code;
use pos_core::ops::{upsert_product, ProductInput};
use pos_core::{FixedClock, Store};

use super::api::DriveClient;
use super::oauth::{auth_url, challenge_for, new_pkce, parse_callback, wait_for_code};
use super::tokens::{MemoryStore, SecretStore, REFRESH_TOKEN};
use super::*;

const T0: i64 = 1_800_000_000_000;

struct TempDir(tempfile::TempDir);

impl TempDir {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }
    fn path(&self) -> &Path {
        self.0.path()
    }
}

#[derive(Default)]
struct FakeDrive {
    files: RefCell<Vec<(RemoteFile, Vec<u8>)>>,
    next: RefCell<u32>,
}

impl RemoteStore for FakeDrive {
    fn upload(&self, name: &str, data: &[u8]) -> Result<RemoteFile, String> {
        let mut next = self.next.borrow_mut();
        *next += 1;
        let file = RemoteFile {
            id: format!("id{next}"),
            name: name.to_string(),
        };
        self.files.borrow_mut().push((file.clone(), data.to_vec()));
        Ok(file)
    }
    fn list(&self) -> Result<Vec<RemoteFile>, String> {
        Ok(self.files.borrow().iter().map(|(f, _)| f.clone()).collect())
    }
    fn download(&self, id: &str) -> Result<Vec<u8>, String> {
        let files = self.files.borrow();
        let found = files.iter().find(|(f, _)| f.id == id);
        found.map(|(_, d)| d.clone()).ok_or("no existe".to_string())
    }
    fn delete(&self, id: &str) -> Result<(), String> {
        self.files.borrow_mut().retain(|(f, _)| f.id != id);
        Ok(())
    }
}

fn owner(clock: &FixedClock) -> Actor {
    use pos_core::Clock;
    let now = clock.now_ms();
    Actor::new("usr-dueno", "Dueño", Role::Owner, now).with_step_up(now)
}

fn store_with_products(dir: &Path, clock: Arc<FixedClock>) -> Store {
    let mut store = Store::open_with_clock(dir.join("pos.db"), "Tienda", clock.clone()).unwrap();
    let dueno = owner(&clock);
    for i in 0..3 {
        upsert_product(
            &dueno,
            &mut store,
            ProductInput {
                name: format!("Producto {i}"),
                price_cents: 1000 + i * 250,
                initial_stock_milli: Some(5000),
                ..ProductInput::default()
            },
        )
        .unwrap();
    }
    store
}

// R73: Entregable de T7.5.
#[test]
fn respaldo_subido_borrado_local_y_restaurado_conserva_el_state_hash() {
    let tmp = TempDir::new();
    let clock = Arc::new(FixedClock::new(T0));
    let store = store_with_products(tmp.path(), clock.clone());
    let hash = store.state_hash().unwrap();
    let code = generate_recovery_code();
    let drive = FakeDrive::default();
    let work = tmp.path().join("trabajo");

    let file = backup_to_drive(&owner(&clock), &store, &drive, &code, &work).unwrap();
    drop(store);
    fs::remove_file(tmp.path().join("pos.db")).unwrap();

    let nuevo = tmp.path().join("restaurada.db");
    let restored = restore_from_drive(
        &owner(&clock),
        &drive,
        &file.id,
        &code,
        &work,
        &nuevo,
        clock.clone(),
    )
    .unwrap();
    assert_eq!(restored.state_hash().unwrap(), hash);
}

#[test]
fn lo_que_se_sube_esta_cifrado_y_no_quedan_copias_en_claro() {
    let tmp = TempDir::new();
    let clock = Arc::new(FixedClock::new(T0));
    let store = store_with_products(tmp.path(), clock.clone());
    let drive = FakeDrive::default();
    let work = tmp.path().join("trabajo");

    backup_to_drive(
        &owner(&clock),
        &store,
        &drive,
        &generate_recovery_code(),
        &work,
    )
    .unwrap();

    let subido = drive.files.borrow()[0].1.clone();
    assert!(subido.starts_with(b"ZYRAB1"));
    assert!(!subido.windows(15).any(|w| w == b"SQLite format 3"));
    let restos: Vec<_> = fs::read_dir(&work).unwrap().collect();
    assert!(restos.is_empty(), "no debe quedar el respaldo en claro");
}

#[test]
fn con_otro_codigo_la_restauracion_falla_y_no_crea_la_base() {
    let tmp = TempDir::new();
    let clock = Arc::new(FixedClock::new(T0));
    let store = store_with_products(tmp.path(), clock.clone());
    let drive = FakeDrive::default();
    let work = tmp.path().join("trabajo");
    let file = backup_to_drive(
        &owner(&clock),
        &store,
        &drive,
        &generate_recovery_code(),
        &work,
    )
    .unwrap();

    let destino = tmp.path().join("no-debe-existir.db");
    let r = restore_from_drive(
        &owner(&clock),
        &drive,
        &file.id,
        &generate_recovery_code(),
        &work,
        &destino,
        clock,
    );
    assert!(r.is_err());
    assert!(!destino.exists());
}

#[test]
fn solo_se_conservan_las_ultimas_8_copias() {
    let tmp = TempDir::new();
    let clock = Arc::new(FixedClock::new(T0));
    let store = store_with_products(tmp.path(), clock.clone());
    let drive = FakeDrive::default();
    drive.upload("otro-archivo.txt", b"ajeno").unwrap();
    let code = generate_recovery_code();
    let work = tmp.path().join("trabajo");

    let mut ultima = None;
    for _ in 0..10 {
        clock.advance(86_400_000);
        let actor = owner(&clock);
        ultima = Some(backup_to_drive(&actor, &store, &drive, &code, &work).unwrap());
    }

    let nombres: Vec<String> = drive.list().unwrap().into_iter().map(|f| f.name).collect();
    assert_eq!(nombres.iter().filter(|n| n.starts_with("zyra-")).count(), 8);
    assert!(nombres.contains(&"otro-archivo.txt".to_string()));
    assert!(nombres.contains(&ultima.unwrap().name));
}

#[test]
fn la_frecuencia_decide_cuando_toca_respaldar() {
    let day = 86_400_000;
    assert!(is_due(Frequency::Weekly, None, T0));
    assert!(!is_due(Frequency::Weekly, Some(T0), T0 + 6 * day));
    assert!(is_due(Frequency::Weekly, Some(T0), T0 + 7 * day));
    assert!(is_due(Frequency::Daily, Some(T0), T0 + day));
    assert!(!is_due(Frequency::Monthly, Some(T0), T0 + 29 * day));
    assert_eq!(Frequency::parse("weekly"), Some(Frequency::Weekly));
    assert_eq!(Frequency::parse("cada rato"), None);
}

#[test]
fn el_llavero_en_memoria_guarda_y_borra_secretos() {
    let s = MemoryStore::default();
    assert_eq!(s.get(REFRESH_TOKEN).unwrap(), None);
    s.set(REFRESH_TOKEN, "abc").unwrap();
    s.set(REFRESH_TOKEN, "def").unwrap();
    assert_eq!(s.get(REFRESH_TOKEN).unwrap().as_deref(), Some("def"));
    s.clear(REFRESH_TOKEN).unwrap();
    assert_eq!(s.get(REFRESH_TOKEN).unwrap(), None);
}

// Vector de prueba de RFC 7636, apéndice B.
#[test]
fn pkce_coincide_con_el_vector_del_rfc_7636() {
    let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    assert_eq!(
        challenge_for(verifier),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
    let p = new_pkce();
    assert_eq!(challenge_for(&p.verifier), p.challenge);
    assert_ne!(new_pkce().verifier, p.verifier);
}

#[test]
fn la_url_de_autorizacion_pide_solo_drive_file_con_pkce() {
    let url = auth_url("cid", "http://127.0.0.1:5555/", "chal", "est").unwrap();
    assert!(url.contains("scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fdrive.file"));
    assert!(url.contains("code_challenge_method=S256"));
    assert!(url.contains("access_type=offline"));
    assert!(!url.contains("client_secret"));
}

#[test]
fn la_respuesta_de_google_se_valida_con_state() {
    let ok = parse_callback("GET /?code=4%2Fabc&state=xyz HTTP/1.1", "xyz").unwrap();
    assert_eq!(ok, "4/abc");
    assert!(parse_callback("GET /?code=abc&state=otro HTTP/1.1", "xyz").is_err());
    assert!(parse_callback("GET /?error=access_denied&state=xyz HTTP/1.1", "xyz").is_err());
    assert!(parse_callback("GET /?state=xyz HTTP/1.1", "xyz").is_err());
    assert!(parse_callback("", "xyz").is_err());
}

#[test]
fn el_puerto_local_recibe_el_codigo_y_responde_una_pagina() {
    let (listener, redirect) = super::oauth::bind_loopback().unwrap();
    let port: u16 = redirect
        .trim_end_matches('/')
        .rsplit(':')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let cliente = std::thread::spawn(move || {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(b"GET /?code=CODIGO&state=est HTTP/1.1\r\nHost: x\r\n\r\n")
            .unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        resp
    });
    let code = wait_for_code(&listener, "est", Duration::from_secs(5)).unwrap();
    assert_eq!(code, "CODIGO");
    assert!(cliente.join().unwrap().contains("200 OK"));
}

#[test]
fn sin_visita_el_puerto_local_vence_por_tiempo() {
    let (listener, _) = super::oauth::bind_loopback().unwrap();
    let r = wait_for_code(&listener, "est", Duration::from_millis(300));
    assert!(r.is_err());
}

/// Servidor HTTP mínimo: responde por ruta y guarda las peticiones recibidas.
fn servidor(
    respuestas: Vec<(&'static str, &'static str)>,
) -> (String, std::thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let h = std::thread::spawn(move || {
        let mut vistas = Vec::new();
        for _ in 0..respuestas.len() {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut buf = vec![0u8; 16384];
            let n = s.read(&mut buf).unwrap();
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let primera = req.lines().next().unwrap_or("").to_string();
            let cuerpo = respuestas
                .iter()
                .find(|(ruta, _)| primera.contains(ruta))
                .map(|(_, c)| *c)
                .unwrap_or("{}");
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{cuerpo}",
                cuerpo.len()
            );
            s.write_all(resp.as_bytes()).unwrap();
            vistas.push(req);
        }
        vistas
    });
    (base, h)
}

#[test]
fn el_cliente_renueva_el_token_sube_y_lista_contra_un_servidor_local() {
    let (base, vistas) = servidor(vec![
        ("/token", r#"{"access_token":"AT"}"#),
        ("/upload/", r#"{"id":"f1","name":"zyra-1.zbak"}"#),
        ("/token", r#"{"access_token":"AT"}"#),
        ("/files?", r#"{"files":[{"id":"f1","name":"zyra-1.zbak"}]}"#),
    ]);
    let client = DriveClient::with_endpoints(
        "cid",
        "sec",
        "RT",
        (
            &format!("{base}/token"),
            &format!("{base}/drive"),
            &format!("{base}/upload"),
        ),
    );
    let f = client.upload("zyra-1.zbak", b"datos").unwrap();
    assert_eq!(f.id, "f1");
    assert_eq!(client.list().unwrap().len(), 1);

    let peticiones = vistas.join().unwrap();
    assert!(peticiones[0].contains("grant_type=refresh_token"));
    assert!(peticiones[0].contains("refresh_token=RT"));
    assert!(peticiones[1]
        .to_lowercase()
        .contains("authorization: bearer at"));
    assert!(peticiones[1].contains("datos"));
}

#[test]
fn el_cliente_rechaza_ids_de_archivo_con_caracteres_de_ruta() {
    let client = DriveClient::with_endpoints(
        "c",
        "s",
        "r",
        (
            "http://127.0.0.1:1",
            "http://127.0.0.1:1",
            "http://127.0.0.1:1",
        ),
    );
    assert!(client.delete("../otro").is_err());
    assert!(client.download("a/b").is_err());
}
