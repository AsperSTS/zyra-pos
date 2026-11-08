//! Huella y rostro como atajo del PIN: solo cuenta local, nunca la huella (R59–R61).

use pos_core::biometric::{self, MAX_FAILURES};
use pos_core::{CoreError, Store};

// R61
#[test]
fn el_atajo_empieza_apagado_y_se_activa_por_usuario() {
    let store = Store::open_memory("Caja").unwrap();
    assert!(!biometric::is_enabled(&store, "usr-1").unwrap());
    assert!(matches!(
        biometric::ensure_can_try(&store, "usr-1"),
        Err(CoreError::Auth(_))
    ));

    biometric::enable(&store, "usr-1").unwrap();
    assert!(biometric::is_enabled(&store, "usr-1").unwrap());
    assert!(!biometric::is_enabled(&store, "usr-2").unwrap());
    assert!(biometric::ensure_can_try(&store, "usr-1").is_ok());

    biometric::disable(&store, "usr-1").unwrap();
    assert!(!biometric::is_enabled(&store, "usr-1").unwrap());
}

// R59: tres fallos seguidos y solo sirve el PIN
#[test]
fn tres_fallos_seguidos_bloquean_el_sensor_hasta_que_entre_con_pin() {
    let store = Store::open_memory("Caja").unwrap();
    biometric::enable(&store, "usr-1").unwrap();
    for esperado in 1..=MAX_FAILURES {
        assert_eq!(
            biometric::record_failure(&store, "usr-1").unwrap(),
            esperado
        );
    }
    let err = biometric::ensure_can_try(&store, "usr-1").unwrap_err();
    assert!(err.to_string().contains("PIN"), "{err}");

    // Entrar con PIN reinicia la cuenta
    biometric::reset_failures(&store, "usr-1").unwrap();
    assert!(biometric::ensure_can_try(&store, "usr-1").is_ok());
}

// R61: el atajo no sobrevive a un cambio de identidad del equipo (por ejemplo, al restaurar un respaldo)
#[test]
fn el_atajo_se_apaga_si_la_base_pasa_a_otro_equipo() {
    let store = Store::open_memory("Caja").unwrap();
    biometric::enable(&store, "usr-1").unwrap();
    store
        .conn
        .execute(
            "UPDATE meta SET value = 'otro-equipo' WHERE key = 'biometric_enabled:usr-1'",
            [],
        )
        .unwrap();
    assert!(!biometric::is_enabled(&store, "usr-1").unwrap());
}

// R61, R64: entrar con el sensor deja constancia y solo funciona donde se activó
#[test]
fn entrar_con_el_sensor_emite_el_evento_de_sesion_y_reinicia_los_fallos() {
    use pos_core::ops;
    let mut store = Store::open_memory("Caja").unwrap();
    let owner = ops::setup_initial_owner(&mut store, "DUEÑO", None, "8306").unwrap();
    let device = store.device_id.clone();

    // Apagado: no entra
    assert!(ops::login_with_sensor(&mut store, &owner.user_id, &device).is_err());

    biometric::enable(&store, &owner.user_id).unwrap();
    biometric::record_failure(&store, &owner.user_id).unwrap();
    let actor = ops::login_with_sensor(&mut store, &owner.user_id, &device).unwrap();
    assert_eq!(actor.user_id, owner.user_id);
    assert_eq!(biometric::failures(&store, &owner.user_id).unwrap(), 0);

    let metodo: String = store
        .conn
        .query_row(
            "SELECT json_extract(payload, '$.method') FROM events
             WHERE kind = 'auth.session_started' ORDER BY seq DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(metodo, "sensor");
}

// R61: una cuenta desactivada no entra con el sensor
#[test]
fn una_cuenta_desactivada_no_entra_con_el_sensor() {
    use pos_core::auth::Role;
    use pos_core::ops;
    let mut store = Store::open_memory("Caja").unwrap();
    let owner = ops::setup_initial_owner(&mut store, "DUEÑO", None, "8306").unwrap();
    let res =
        ops::create_user(&owner, &mut store, "Pedro", "PEDRO", "5678", Role::Cashier).unwrap();
    let id = res["id"].as_str().unwrap().to_string();
    biometric::enable(&store, &id).unwrap();
    ops::set_user_active(&owner, &mut store, &id, false).unwrap();
    let device = store.device_id.clone();
    assert!(ops::login_with_sensor(&mut store, &id, &device).is_err());
}
