//! Shell de Tauri: expone el núcleo a la UI y arranca el servidor de la LAN.

pub mod commands;
pub mod compat;
mod discovery;
pub mod drive;
pub mod error;
pub mod labels;
mod link;
mod peers;
pub mod printer;
mod security;
pub mod sensor;
mod server;
mod state;
pub mod sync;
pub use error::AppError;
pub use sync::*;

use std::path::PathBuf;
use std::sync::mpsc::{self};
use std::sync::Arc;
#[cfg(desktop)]
use std::time::Duration;

use peers::paired_peer_ids;
use pos_core::Store;
pub use state::{lock, notify_data_changed, AppState, SyncTrigger};
use tauri::Manager;

/// Idle state for the traffic light: no network, no pairs, or waiting to connect.
pub fn idle_link(state: &AppState) -> (&'static str, String) {
    if local_ip_address::local_ip().is_err() {
        ("offline", "Sin WiFi".to_string())
    } else if paired_peer_ids(state).is_empty() {
        ("unpaired", "Sin equipos emparejados".to_string())
    } else {
        ("searching", "Buscando los equipos en la red".to_string())
    }
}

/// Recalcula el semáforo solo si está en reposo; no interrumpe una sincronización.
pub fn refresh_idle_link(state: &AppState) {
    let current = link::current(state).state;
    if matches!(
        current,
        "offline" | "unpaired" | "searching" | "away" | "new_device"
    ) {
        let (next, detail) = idle_link(state);
        link::set_link(state, next, &detail);
    }
}

/// Mantiene vivo el anuncio mDNS mientras la app esté abierta.
pub struct Announcement(#[allow(dead_code)] Option<discovery::Discovery>);

/// Carpeta de datos: `POS_DATA_DIR` si existe, si no la del sistema.
fn resolve_data_dir(app: &tauri::App) -> Result<PathBuf, String> {
    match std::env::var("POS_DATA_DIR") {
        Ok(value) => Ok(PathBuf::from(value)),
        Err(_) => app
            .path()
            .app_data_dir()
            .map_err(|e| format!("No hay carpeta de datos: {e}")),
    }
}

/// Abre la base local, vacía en el primer arranque (R54). En el teléfono el catálogo llega
/// del equipo principal en la primera sincronización.
fn open_store(data_dir: &std::path::Path) -> Result<Store, Box<dyn std::error::Error>> {
    std::fs::create_dir_all(data_dir)?;
    // R54: una tienda real arranca vacía; los datos demo solo se cargan si el dueño lo pide al configurar.
    Ok(Store::open(data_dir.join("pos.db"), "Zyra")?)
}

/// Arranca el anuncio mDNS; si falla, la app sigue sin descubrimiento automático.
fn start_discovery(store: &Store, port: u16, sync_tx: &mpsc::Sender<SyncTrigger>) -> Announcement {
    let found_tx = sync_tx.clone();
    let gone_tx = sync_tx.clone();
    let started = discovery::start(
        &store.device_id,
        &store.short_code,
        port,
        move |device_id, address| {
            let _ = found_tx.send(SyncTrigger::Seen { device_id, address });
        },
        move |device_id| {
            let _ = gone_tx.send(SyncTrigger::Gone { device_id });
        },
    );
    match started {
        Ok(discovery) => Announcement(Some(discovery)),
        Err(error) => {
            eprintln!("Zyra: sin descubrimiento automático: {error}");
            Announcement(None)
        }
    }
}

/// Arma el estado compartido, el servidor LAN, el anuncio y el hilo de sincronización.
fn setup_app(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let data_dir = resolve_data_dir(app)?;
    let mut store = open_store(&data_dir)?;
    let port = std::env::var("POS_PORT")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(47821);
    // Cada cambio local avisa al hilo de sincronización.
    let (sync_tx, sync_rx) = mpsc::channel::<SyncTrigger>();
    let local_tx = sync_tx.clone();
    store.set_on_change(move || {
        let _ = local_tx.send(SyncTrigger::Local);
    });
    let announcement = start_discovery(&store, port, &sync_tx);
    let state = Arc::new(AppState::new(store, data_dir, port, sync_tx.clone()));
    let _ = state.app.set(app.handle().clone());
    #[cfg(mobile)]
    let _ = state.sensor.set(Box::new(sensor::SensorMovil {
        app: app.handle().clone(),
    }));
    app.manage(state.clone());
    let (idle, detail) = idle_link(&state);
    link::set_link(&state, idle, &detail);
    tauri::async_runtime::spawn(server::serve(state.clone(), port));
    app.manage(announcement);

    let worker_state = state.clone();
    let worker_app = app.handle().clone();
    std::thread::spawn(move || commands::sync::sync_worker(sync_rx, worker_state, worker_app));
    #[cfg(desktop)]
    {
        let drive_state = state.clone();
        std::thread::spawn(move || commands::drive::auto_backup_loop(drive_state));
        // Barra de título del sistema oscura en ambos temas de la app (dueño, 17 nov 2026).
        for window in app.webview_windows().values() {
            let _ = window.set_theme(Some(tauri::Theme::Dark));
        }
    }
    // Al abrir la app, se revisa a los equipos conocidos una vez.
    let _ = sync_tx.send(SyncTrigger::All);
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().plugin(tauri_plugin_opener::init());
    // Huella y rostro: solo en el teléfono.
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_biometric::init());
    // Notificaciones del sistema solo en escritorio: iOS no las usa aquí.
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_notification::init());
    let result = builder
        .setup(setup_app)
        .on_window_event(|window, event| {
            let Some(state) = window.try_state::<Arc<AppState>>() else {
                return;
            };
            match event {
                // Al volver a la app se revisa a los equipos: el sistema pudo
                // pausar la red mientras estaba en segundo plano.
                tauri::WindowEvent::Focused(true) => {
                    refresh_idle_link(&state);
                    let _ = state.trigger.send(SyncTrigger::All);
                }
                // En iPhone, perder el foco significa pasar a segundo plano:
                // se avisa de salida antes de que el sistema congele la app.
                #[cfg(mobile)]
                tauri::WindowEvent::Focused(false) => {
                    let _ = say_goodbye(&state);
                }
                // Al cerrar la Mac se avisa y se espera un instante a que salga.
                #[cfg(desktop)]
                tauri::WindowEvent::CloseRequested { .. } => {
                    if let Ok(done) = say_goodbye(&state) {
                        let _ = done.recv_timeout(Duration::from_millis(1200));
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(commands::register())
        .run(tauri::generate_context!());
    if let Err(error) = result {
        eprintln!("error al arrancar Zyra: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod e2e;
