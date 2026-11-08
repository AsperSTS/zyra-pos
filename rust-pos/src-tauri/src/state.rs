//! Estado compartido de la aplicación. Vive aparte de `lib.rs` para que los módulos
//! hijos (`server`, `sync`, `link`) no dependan del archivo raíz.

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use pos_core::{Actor, Store};
use tauri::Emitter;

use crate::security::{PendingPairing, ReplayGuard};
use crate::sensor::{Sensor, SinSensor};

/// Estado de la conexión con los demás equipos (semáforo de la interfaz).
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct LinkInfo {
    pub state: &'static str,
    pub detail: String,
}

/// Toma un candado sin entrar en pánico. Si otro hilo falló con el candado tomado,
/// se recupera el contenido: SQLite ya garantiza que cada escritura es atómica.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct AppState {
    pub store: Mutex<Store>,
    pub data_dir: PathBuf,
    pub port: u16,
    pub pairing: Mutex<Option<PendingPairing>>,
    pub replay: Mutex<ReplayGuard>,
    pub trigger: Sender<SyncTrigger>,
    /// Para avisar a la interfaz. Se fija en `setup`; en pruebas queda vacío.
    pub app: OnceLock<tauri::AppHandle>,
    /// Semáforo de conexión: ver `link::set_link`.
    pub link: Mutex<LinkInfo>,
    /// Equipos emparejados que se están anunciando en la red ahora mismo.
    pub online: Mutex<std::collections::HashSet<String>>,
    /// Contador de fallos consecutivos por equipo para modo apagón (R77).
    pub sync_failures: Mutex<std::collections::HashMap<String, u32>>,
    /// Usuario / actor autenticado actualmente en la terminal.
    pub current_actor: Mutex<Option<Actor>>,
    /// Sensor biométrico. Se fija en `setup` solo en el teléfono; sin él se usa `SinSensor`.
    pub sensor: OnceLock<Box<dyn Sensor>>,
}

impl AppState {
    /// El sensor de este equipo (o uno que nunca está disponible).
    pub fn sensor(&self) -> &dyn Sensor {
        self.sensor.get().map(|b| b.as_ref()).unwrap_or(&SinSensor)
    }

    /// Estado inicial: sin emparejamiento en curso, semáforo desconectado y nadie autenticado.
    pub fn new(store: Store, data_dir: PathBuf, port: u16, trigger: Sender<SyncTrigger>) -> Self {
        Self {
            store: Mutex::new(store),
            data_dir,
            port,
            pairing: Mutex::new(None),
            replay: Mutex::new(ReplayGuard::default()),
            trigger,
            app: OnceLock::new(),
            link: Mutex::new(LinkInfo {
                state: "offline",
                detail: String::new(),
            }),
            online: Mutex::new(Default::default()),
            sync_failures: Mutex::new(Default::default()),
            current_actor: Mutex::new(None),
            sensor: OnceLock::new(),
        }
    }
}

/// Le avisa a la interfaz que los datos cambiaron y debe recargarse.
pub fn notify_data_changed(state: &AppState) {
    if let Some(app) = state.app.get() {
        let _ = app.emit("data-changed", ());
    }
}

/// Motivos para revisar la sincronización. Se juntan y se procesan en lote.
pub enum SyncTrigger {
    /// Este equipo guardó un hecho nuevo.
    Local,
    /// Se abrió o volvió a primer plano la app: revisar a todos.
    All,
    /// Apareció en la red un equipo conocido, posiblemente con otra IP.
    Seen { device_id: String, address: String },
    /// Un equipo conocido dejó de anunciarse en la red.
    Gone { device_id: String },
}
