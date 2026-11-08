//! Comandos de huella y rostro (R59–R61). El sensor lo valida el sistema operativo; aquí solo se decide qué hacer
//! con su respuesta. En la PC no hay sensor y todo cae al PIN.

use super::auth::open_session;
use super::prelude::*;
use crate::sensor::SensorError;
use pos_core::biometric;

/// Lo que la pantalla de acceso necesita saber para ofrecer (o no) el botón de huella.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BiometricStatus {
    /// Hay un sensor dado de alta en el teléfono.
    available: bool,
    /// El usuario activó el atajo en este equipo.
    enabled: bool,
    /// El sensor falló 3 veces seguidas: solo sirve el PIN.
    locked: bool,
    /// "faceId", "touchId" o "ninguno". La pantalla lo usa para decir "Face ID" o "huella".
    kind: &'static str,
}

#[tauri::command]
pub(crate) fn biometric_status(
    state: State<'_, Arc<AppState>>,
    user_id: String,
) -> Result<BiometricStatus, AppError> {
    status(&state, &user_id)
}

fn status(state: &AppState, user_id: &str) -> Result<BiometricStatus, AppError> {
    let store = lock(&state.store);
    Ok(BiometricStatus {
        available: state.sensor().disponible(),
        enabled: biometric::is_enabled(&store, user_id)?,
        locked: biometric::failures(&store, user_id)? >= biometric::MAX_FAILURES,
        kind: state.sensor().tipo(),
    })
}

/// Activa el atajo para quien tiene la sesión abierta. Pide el PIN otra vez y una lectura del sensor (R61).
#[tauri::command]
pub(crate) fn enable_biometric(
    state: State<'_, Arc<AppState>>,
    pin: String,
) -> Result<(), AppError> {
    enable(&state, &pin)
}

/// El sensor se consulta sin candados: la pantalla del sistema puede tardar y no debe frenar a los demás comandos.
fn enable(state: &AppState, pin: &str) -> Result<(), AppError> {
    let actor = current_actor(state)?;
    {
        let store = lock(&state.store);
        let user = queries::get_user_by_id(&store.conn, &actor.user_id)?
            .ok_or_else(|| AppError::new("user_not_found", "Usuario no encontrado."))?;
        if !pos_core::auth::verify_pin(pin, &user.pin_hash) {
            return Err(AppError::new("invalid_pin", "PIN incorrecto."));
        }
    }
    if !state.sensor().disponible() {
        return Err(AppError::new(
            "biometric_unavailable",
            "Este teléfono no tiene huella o rostro configurados.",
        ));
    }
    state
        .sensor()
        .verificar("Activar la huella para entrar")
        .map_err(|e| match e {
            SensorError::Cancelado => AppError::new("biometric_cancelled", sensor_message(&e)),
            SensorError::Fallido(_) => AppError::new("biometric_failed", sensor_message(&e)),
        })?;
    Ok(biometric::enable(&lock(&state.store), &actor.user_id)?)
}

#[tauri::command]
pub(crate) fn disable_biometric(state: State<'_, Arc<AppState>>) -> Result<(), AppError> {
    let actor = current_actor(&state)?;
    Ok(biometric::disable(&lock(&state.store), &actor.user_id)?)
}

/// Mensaje tras un fallo del sensor, con los intentos que quedan.
fn failure_message(total: u32) -> String {
    if total >= biometric::MAX_FAILURES {
        "Huella bloqueada tras 3 intentos fallidos. Ingrese su PIN.".to_string()
    } else {
        format!(
            "No se reconoció la huella ({total}/{}). Reintente o use su PIN.",
            biometric::MAX_FAILURES
        )
    }
}

/// Texto para la pantalla cuando el sensor no verificó a la persona.
fn sensor_message(err: &SensorError) -> String {
    match err {
        SensorError::Cancelado => "Verificación cancelada. Use su PIN.".to_string(),
        SensorError::Fallido(texto) => texto.clone(),
    }
}

/// Cuenta un fallo real del sensor y arma el error para la interfaz. Cancelar no cuenta (R59).
fn sensor_failed(store: &Store, user_id: &str, err: &SensorError) -> AppError {
    if *err == SensorError::Cancelado {
        return AppError::new("biometric_cancelled", sensor_message(err));
    }
    match biometric::record_failure(store, user_id) {
        Ok(total) => AppError::new("biometric_failed", failure_message(total)),
        Err(e) => AppError::from(e),
    }
}

#[tauri::command]
pub(crate) fn login_biometric(
    state: State<'_, Arc<AppState>>,
    user_id: String,
) -> Result<dto::AuthUser, AppError> {
    login(&state, &user_id)
}

fn login(state: &AppState, user_id: &str) -> Result<dto::AuthUser, AppError> {
    biometric::ensure_can_try(&lock(&state.store), user_id)?;
    if !state.sensor().disponible() {
        return Err(AppError::new(
            "biometric_unavailable",
            "Este teléfono no tiene huella o rostro configurados. Use su PIN.",
        ));
    }
    // Sin candados mientras el sistema operativo muestra su pantalla.
    let verificado = state.sensor().verificar("Acceso a la terminal");
    let mut store = lock(&state.store);
    if let Err(err) = verificado {
        return Err(sensor_failed(&store, user_id, &err));
    }
    let device_id = store.device_id.clone();
    let actor = ops::login_with_sensor(&mut store, user_id, &device_id)?;
    open_session(state, &store, actor)
}

/// Reautenticación para una operación riesgosa con el sensor en lugar del PIN (R60).
#[tauri::command]
pub(crate) fn reauth_biometric(state: State<'_, Arc<AppState>>) -> Result<(), AppError> {
    reauth(&state)
}

fn reauth(state: &AppState) -> Result<(), AppError> {
    let user_id = current_actor(state)?.user_id;
    biometric::ensure_can_try(&lock(&state.store), &user_id)?;
    let verificado = state.sensor().verificar("Confirmar la operación");
    let store = lock(&state.store);
    if let Err(err) = verificado {
        return Err(sensor_failed(&store, &user_id, &err));
    }
    biometric::reset_failures(&store, &user_id)?;
    let now = pos_core::now_ms();
    let mut guard = lock(&state.current_actor);
    let actor = guard
        .as_mut()
        .ok_or_else(|| AppError::new("unauthorized", "Inicie sesión primero."))?;
    actor.renew_step_up(now);
    actor.touch(now);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sensor::{Sensor, SensorError};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;

    /// Sensor de mentira: acepta o rechaza según se le diga.
    struct Falso {
        acepta: Arc<AtomicBool>,
    }

    impl Sensor for Falso {
        fn disponible(&self) -> bool {
            true
        }
        fn verificar(&self, _motivo: &str) -> Result<(), SensorError> {
            if self.acepta.load(Ordering::SeqCst) {
                Ok(())
            } else {
                Err(SensorError::Fallido("rechazado".into()))
            }
        }
    }

    /// Estado con un dueño (PIN 8306) y un sensor falso. Devuelve el interruptor del sensor.
    fn escenario() -> (AppState, String, Arc<AtomicBool>) {
        let acepta = Arc::new(AtomicBool::new(true));
        let (state, user) = escenario_con(Box::new(Falso {
            acepta: acepta.clone(),
        }));
        (state, user, acepta)
    }

    /// Estado con un dueño (PIN 8306) y el sensor que se indique.
    fn escenario_con(sensor: Box<dyn Sensor>) -> (AppState, String) {
        let mut store = Store::open_memory("huella").unwrap();
        let owner = ops::setup_initial_owner(&mut store, "DUEÑO", None, "8306").unwrap();
        let (tx, _rx) = mpsc::channel();
        let state = AppState::new(store, PathBuf::new(), 0, tx);
        let _ = state.sensor.set(sensor);
        let mut owner_actor = Actor::system();
        owner_actor.user_id = owner.user_id.clone();
        *lock(&state.current_actor) = Some(owner_actor);
        (state, owner.user_id)
    }

    fn cerrar_sesion(state: &AppState) {
        *lock(&state.current_actor) = None;
    }

    // R61: pide el PIN al activar
    #[test]
    fn activar_la_huella_exige_el_pin_correcto() {
        let (state, user, _) = escenario();
        assert!(enable(&state, "0000").is_err());
        assert!(!biometric::is_enabled(&lock(&state.store), &user).unwrap());
        assert!(enable(&state, "8306").is_ok());
        assert!(biometric::is_enabled(&lock(&state.store), &user).unwrap());
    }

    // R59: la huella reemplaza al PIN para abrir sesión
    #[test]
    fn con_la_huella_activada_se_abre_sesion_sin_pin() {
        let (state, user, _) = escenario();
        enable(&state, "8306").unwrap();
        cerrar_sesion(&state);
        assert!(current_actor(&state).is_err());

        let entrada = login(&state, &user).unwrap();
        assert_eq!(entrada.id, user);
        assert_eq!(current_actor(&state).unwrap().user_id, user);
    }

    // R61: sin activar en este equipo no entra
    #[test]
    fn sin_activar_la_huella_no_abre_sesion() {
        let (state, user, _) = escenario();
        cerrar_sesion(&state);
        assert!(login(&state, &user).is_err());
        assert!(current_actor(&state).is_err());
    }

    // R59: tres fallos y solo sirve el PIN, aunque el sensor ya acepte
    // R59: cancelar la pantalla de huella no cuenta como fallo del sensor
    #[test]
    fn cancelar_la_pantalla_de_huella_no_bloquea_el_sensor() {
        struct Cancela;
        impl Sensor for Cancela {
            fn disponible(&self) -> bool {
                true
            }
            fn verificar(&self, _: &str) -> Result<(), SensorError> {
                Err(SensorError::Cancelado)
            }
        }
        let (state, user) = escenario_con(Box::new(Cancela));
        // Activación previa (en la app la hace el sensor con PIN); aquí solo importa el inicio de sesión.
        biometric::enable(&lock(&state.store), &user).unwrap();
        cerrar_sesion(&state);
        for _ in 0..5 {
            let err = login(&state, &user).unwrap_err();
            assert_eq!(err.code, "biometric_cancelled");
        }
        assert!(!status(&state, &user).unwrap().locked);
    }

    #[test]
    fn tres_rechazos_del_sensor_bloquean_la_huella_hasta_entrar_con_pin() {
        let (state, user, acepta) = escenario();
        enable(&state, "8306").unwrap();
        cerrar_sesion(&state);
        acepta.store(false, Ordering::SeqCst);
        for _ in 0..3 {
            assert!(login(&state, &user).is_err());
        }
        acepta.store(true, Ordering::SeqCst);
        let err = login(&state, &user).unwrap_err();
        assert!(err.message.contains("PIN"), "{}", err.message);
        assert!(status(&state, &user).unwrap().locked);

        // Entrar con PIN reinicia la cuenta
        let mut store = lock(&state.store);
        let device = store.device_id.clone();
        let actor = ops::login(&mut store, "DUEÑO", "8306", &device).unwrap();
        open_session(&state, &store, actor).unwrap();
        drop(store);
        assert!(!status(&state, &user).unwrap().locked);
    }

    // R60: la huella sirve para confirmar una operación riesgosa
    #[test]
    fn la_huella_renueva_la_reautenticacion_para_operaciones_riesgosas() {
        let (state, _user, acepta) = escenario();
        enable(&state, "8306").unwrap();
        // Paso de PIN vencido
        if let Some(a) = lock(&state.current_actor).as_mut() {
            a.step_up_ms = Some(0);
        }
        acepta.store(false, Ordering::SeqCst);
        assert!(reauth(&state).is_err());
        assert_eq!(
            lock(&state.current_actor).as_ref().unwrap().step_up_ms,
            Some(0)
        );

        acepta.store(true, Ordering::SeqCst);
        assert!(reauth(&state).is_ok());
        let paso = lock(&state.current_actor)
            .as_ref()
            .unwrap()
            .step_up_ms
            .unwrap();
        assert!(pos_core::now_ms() - paso < 5_000);
    }

    // Face ID: el estado dice qué hardware es para que la pantalla no hable de "huella" en un iPhone con rostro
    struct Rostro;
    impl Sensor for Rostro {
        fn disponible(&self) -> bool {
            true
        }
        fn tipo(&self) -> &'static str {
            "faceId"
        }
        fn verificar(&self, _: &str) -> Result<(), SensorError> {
            Ok(())
        }
    }

    #[test]
    fn el_estado_indica_face_id_cuando_el_hardware_es_rostro() {
        let (state, user) = escenario_con(Box::new(Rostro));
        let estado = status(&state, &user).unwrap();
        assert!(estado.available);
        assert_eq!(estado.kind, "faceId");
    }

    #[test]
    fn en_la_pc_no_hay_sensor_y_todo_cae_al_pin() {
        let mut store = Store::open_memory("pc").unwrap();
        let owner = ops::setup_initial_owner(&mut store, "DUEÑO", None, "8306").unwrap();
        let (tx, _rx) = mpsc::channel();
        let state = AppState::new(store, PathBuf::new(), 0, tx);
        assert!(!status(&state, &owner.user_id).unwrap().available);
        assert!(login(&state, &owner.user_id).is_err());
    }
}
