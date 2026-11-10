//! Pruebas de autenticación, roles, actor y seguridad (R47–R50, R59, R60, R64).

use pos_core::auth::{self, Actor, Permission, Role};
use pos_core::error::CoreError;
use pos_core::ops::{self, ProductInput};
use pos_core::store::Store;

#[test]
fn cajero_que_intenta_entrada_stock_da_error_de_permiso() {
    // R47, R48: Cajero no tiene permiso para entrada_stock
    let mut store = Store::open_memory("Caja").unwrap();
    let cajero = Actor::new("usr_cajero", "JUANA", Role::Cashier, pos_core::now_ms());

    let err = ops::add_stock(&cajero, &mut store, "prod_1", 5000, "compra", "nota");
    assert!(
        matches!(err, Err(CoreError::Permission(_))),
        "Se esperaba CoreError::Permission pero fue: {err:?}"
    );
}

#[test]
fn dueno_que_cancela_sin_reautenticarse_da_error_de_step_up() {
    // R60: Cancelar venta es operación riesgosa y exige step-up reciente (<= 60s)
    let mut store = Store::open_memory("Caja").unwrap();
    let dueno_sin_step_up = Actor::new("usr_dueno", "DUEÑO", Role::Owner, pos_core::now_ms());

    let err = ops::cancel_sale(&dueno_sin_step_up, &mut store, "sale_1", "error");
    assert!(
        matches!(err, Err(CoreError::StepUpRequired)),
        "Se esperaba CoreError::StepUpRequired pero fue: {err:?}"
    );
}

#[test]
fn dueno_que_cancela_tras_reautenticarse_tiene_exito() {
    // R60: Con step-up reciente, la operación riesgosa se valida
    let mut store = Store::open_memory("Caja").unwrap();
    let now = pos_core::now_ms();
    let dueno = Actor::new("usr_dueno", "DUEÑO", Role::Owner, now).with_step_up(now);

    // Creamos un producto y una venta para cancelar
    let prod = ops::upsert_product(
        &dueno,
        &mut store,
        ProductInput {
            id: Some("prod_1".to_string()),
            barcode: Some("7501000000001".to_string()),
            internal_code: None,
            name: "SABRITAS".to_string(),
            category: None,
            price_cents: 1800,
            cost_cents: Some(1000),
            unit: Some("PIEZA".to_string()),
            stock_min_milli: Some(1000),
            active: Some(true),
            barcodes: None,
            initial_stock_milli: Some(10_000),
            ..Default::default()
        },
    )
    .unwrap();
    let prod_id = prod["id"].as_str().unwrap();

    let sale = ops::create_sale(
        &dueno,
        &mut store,
        ops::SaleInput {
            items: vec![ops::SaleItemInput {
                product_id: Some(prod_id.to_string()),
                code: None,
                name: None,
                qty_milli: 1000,
                unit_price_cents: 1800,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: "efectivo".to_string(),
            paid_cents: 2000,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: String::new(),
        },
    )
    .unwrap();
    let sale_id = sale["id"].as_str().unwrap();

    let cancel = ops::cancel_sale(&dueno, &mut store, sale_id, "cliente se arrepintió");
    assert!(cancel.is_ok(), "Falló la cancelación: {cancel:?}");
}

#[test]
fn sesion_expira_tras_15_minutos_sin_actividad() {
    // R59: Sesión inactiva por más de 15 minutos expira
    let now = 1_000_000_000_000i64;
    let mut actor = Actor::new("usr_1", "MARIA", Role::Cashier, now);

    assert!(auth::require_at(&actor, Permission::Vender, now).is_ok());

    // 14 minutos después: todavía válida
    let t_14min = now + (14 * 60 * 1000);
    assert!(auth::require_at(&actor, Permission::Vender, t_14min).is_ok());

    // 16 minutos después sin actividad: expirada
    let t_16min = now + (16 * 60 * 1000);
    let err = auth::require_at(&actor, Permission::Vender, t_16min);
    assert!(matches!(err, Err(CoreError::SessionExpired)));

    // Si hubo actividad (touch), se renueva
    actor.touch(t_14min);
    assert!(auth::require_at(&actor, Permission::Vender, t_16min).is_ok());
}

#[test]
fn step_up_expira_a_los_60_segundos() {
    // R60: Reautenticación válida por 60 segundos
    let now = 1_000_000_000_000i64;
    let actor = Actor::new("usr_1", "DUEÑA", Role::Owner, now).with_step_up(now);

    assert!(auth::require_at(&actor, Permission::CancelarVenta, now + 30_000).is_ok());

    let err = auth::require_at(&actor, Permission::CancelarVenta, now + 65_000);
    assert!(matches!(err, Err(CoreError::StepUpRequired)));
}

#[test]
fn setup_inicial_crea_dueno_y_bloquea_segundo_setup() {
    // R47, R50: Primer arranque crea el dueño con PIN elegido (no fijo)
    let mut store = Store::open_memory("Caja").unwrap();

    let owner = ops::setup_initial_owner(&mut store, "Zyra", Some("ZYRA"), "8306").unwrap();
    assert_eq!(owner.name, "ZYRA");
    assert_eq!(owner.role, Role::Owner);

    // Un segundo intento de setup debe fallar
    let second = ops::setup_initial_owner(&mut store, "Otro", Some("OTRO"), "9417");
    assert!(matches!(second, Err(CoreError::Auth(_))));
}

#[test]
fn bloqueo_por_fuerza_bruta_tras_cinco_intentos_fallidos() {
    // R50: 5 intentos fallidos bloquean por 5 minutos
    let mut store = Store::open_memory("Caja").unwrap();
    ops::setup_initial_owner(&mut store, "ADMIN", None, "8306").unwrap();

    for _ in 0..auth::MAX_FAILED_ATTEMPTS {
        let err = ops::login(&mut store, "ADMIN", "9999", "dev_1");
        assert!(matches!(err, Err(CoreError::Auth(_))));
    }

    // El sexto intento devuelve AccountLocked aunque el PIN sea correcto
    let err_locked = ops::login(&mut store, "ADMIN", "8306", "dev_1");
    assert!(
        matches!(err_locked, Err(CoreError::AccountLocked)),
        "Se esperaba CoreError::AccountLocked pero fue: {err_locked:?}"
    );
}

#[test]
fn login_correcto_limpia_intentos_fallidos() {
    // R50: Un acceso correcto resetea los intentos acumulados
    let mut store = Store::open_memory("Caja").unwrap();
    ops::setup_initial_owner(&mut store, "ADMIN", None, "8306").unwrap();

    for _ in 0..3 {
        let _ = ops::login(&mut store, "ADMIN", "9999", "dev_1");
    }

    let ok = ops::login(&mut store, "ADMIN", "8306", "dev_1");
    assert!(ok.is_ok());

    let failures = auth::recent_failures(&store.conn, "ADMIN", pos_core::now_ms()).unwrap();
    assert_eq!(failures, 0);
}

#[test]
fn intento_con_usuario_inexistente_da_el_mismo_error_que_pin_malo() {
    // No debe revelar si el usuario existe o no
    let mut store = Store::open_memory("Caja").unwrap();
    ops::setup_initial_owner(&mut store, "ADMIN", None, "8306").unwrap();

    let err_inexistente = ops::login(&mut store, "NO_EXISTE", "8306", "dev_1");
    let err_pin_malo = ops::login(&mut store, "ADMIN", "9999", "dev_1");

    match (err_inexistente, err_pin_malo) {
        (Err(CoreError::Auth(msg1)), Err(CoreError::Auth(msg2))) => {
            assert_eq!(msg1, "Usuario o PIN incorrectos.");
            assert_eq!(msg2, "Usuario o PIN incorrectos.");
        }
        other => panic!("Esperado Auth en ambos pero fue: {other:?}"),
    }
}

#[test]
fn rechaza_pines_debiles_y_de_longitud_incorrecta() {
    // R50: Exactamente 4 dígitos y rechazar obvios
    for bad in &["123", "12345", "abcd", ""] {
        assert!(
            matches!(auth::validate_pin(bad), Err(CoreError::Auth(_))),
            "Debe fallar para {bad}"
        );
    }

    for weak in &["0000", "1234", "1111", "4321"] {
        assert!(
            matches!(auth::validate_pin(weak), Err(CoreError::WeakPin(_))),
            "Debe fallar como débil para {weak}"
        );
    }
}

#[test]
fn dos_usuarios_con_el_mismo_pin_tienen_hashes_distintos() {
    // R50: Sal aleatoria en PBKDF2
    let (h1, s1) = auth::hash_pin("8306", None);
    let (h2, s2) = auth::hash_pin("8306", None);

    assert_ne!(s1, s2);
    assert_ne!(h1, h2);
    assert!(auth::verify_pin("8306", &auth::format_pin_hash(&h1, &s1)));
    assert!(auth::verify_pin("8306", &auth::format_pin_hash(&h2, &s2)));
}

#[test]
fn no_se_puede_desactivar_al_unico_administrador() {
    // R47: Desactivar al único admin dejaría el sistema sin administración
    let mut store = Store::open_memory("Caja").unwrap();
    let owner = ops::setup_initial_owner(&mut store, "Zyra", None, "8306").unwrap();

    let err = ops::set_user_active(&owner, &mut store, &owner.user_id, false);
    assert!(matches!(err, Err(CoreError::Auth(_))));
}

#[test]
fn cajero_puede_hacer_alta_rapida_pero_no_editar_producto() {
    // R47: Cajero puede alta_rapida_producto pero no editar_producto
    let mut store = Store::open_memory("Caja").unwrap();
    let cajero = Actor::new("usr_caj", "JUANA", Role::Cashier, pos_core::now_ms());

    // Alta rápida (nuevo producto): Permitida
    let prod = ops::upsert_product(
        &cajero,
        &mut store,
        ProductInput {
            id: Some("prod_nuevo".to_string()),
            barcode: Some("7501000000099".to_string()),
            internal_code: None,
            name: "CHICLE".to_string(),
            category: None,
            price_cents: 200,
            cost_cents: Some(100),
            unit: Some("PIEZA".to_string()),
            stock_min_milli: Some(1000),
            active: Some(true),
            barcodes: None,
            initial_stock_milli: None,
            ..Default::default()
        },
    );
    assert!(prod.is_ok(), "El cajero debe poder hacer alta rápida");

    // Edición de producto existente: Prohibida para cajero
    let edit = ops::upsert_product(
        &cajero,
        &mut store,
        ProductInput {
            id: Some("prod_nuevo".to_string()),
            barcode: Some("7501000000099".to_string()),
            internal_code: None,
            name: "CHICLE MENTA".to_string(),
            category: None,
            price_cents: 300,
            cost_cents: Some(100),
            unit: Some("PIEZA".to_string()),
            stock_min_milli: Some(1000),
            active: Some(true),
            barcodes: None,
            initial_stock_milli: None,
            ..Default::default()
        },
    );
    assert!(
        matches!(edit, Err(CoreError::Permission(_))),
        "Cajero no debe poder editar productos existentes"
    );
}

#[test]
fn login_emite_auth_session_started_con_actor_id() {
    // R49, R64: Todo login emite auth.session_started firmado con actor_id
    let mut store = Store::open_memory("Caja").unwrap();
    let owner = ops::setup_initial_owner(&mut store, "ZYRA", None, "8306").unwrap();

    let logged = ops::login(&mut store, "ZYRA", "8306", "dispositivo_1").unwrap();
    assert_eq!(logged.user_id, owner.user_id);

    let events = store.all_events().unwrap();
    let session_ev = events
        .iter()
        .rfind(|e| e.kind == "auth.session_started")
        .unwrap();
    assert_eq!(session_ev.actor_id, owner.user_id);
    assert_eq!(session_ev.payload["user_id"], owner.user_id);
    assert_eq!(session_ev.payload["device_id"], "dispositivo_1");
}

#[test]
fn cambiar_el_propio_pin_exige_el_actual_a_un_cajero_pero_no_al_admin() {
    // R47, R50: Cajero debe validar su PIN actual; Admin puede resetearlo sin saberlo
    let mut store = Store::open_memory("Caja").unwrap();
    let admin = ops::setup_initial_owner(&mut store, "ADMIN", None, "8306").unwrap();

    let cajero_res =
        ops::create_user(&admin, &mut store, "Pedro", "PEDRO", "5678", Role::Cashier).unwrap();
    let cajero_id = cajero_res["id"].as_str().unwrap();
    let cajero = Actor::new(cajero_id, "PEDRO", Role::Cashier, pos_core::now_ms());

    // Cajero intenta cambiar su PIN con PIN actual erróneo
    let err_pin = ops::change_pin(&cajero, &mut store, cajero_id, "9417", Some("0000"));
    assert!(matches!(err_pin, Err(CoreError::Auth(_))));

    // Cajero cambia su PIN con PIN actual correcto
    let ok_cajero = ops::change_pin(&cajero, &mut store, cajero_id, "9417", Some("5678"));
    assert!(ok_cajero.is_ok());

    // Admin cambia el PIN del cajero sin saber el actual
    let ok_admin = ops::change_pin(&admin, &mut store, cajero_id, "7295", None);
    assert!(ok_admin.is_ok());

    // Cajero ahora entra con el nuevo PIN
    let login_nuevo = ops::login(&mut store, "PEDRO", "7295", "dev_1");
    assert!(login_nuevo.is_ok());
}

// R47, R60: un administrador no puede tomar la cuenta del dueño cambiándole el PIN
#[test]
fn un_administrador_no_puede_cambiar_el_pin_del_dueno() {
    let mut store = Store::open_memory("Caja").unwrap();
    let owner = ops::setup_initial_owner(&mut store, "DUEÑO", None, "8306").unwrap();
    let admin_res =
        ops::create_user(&owner, &mut store, "Ana", "ANA", "4821", Role::Admin).unwrap();
    let admin_id = admin_res["id"].as_str().unwrap();
    let now = pos_core::now_ms();
    let admin = Actor::new(admin_id, "ANA", Role::Admin, now).with_step_up(now);

    let err = ops::change_pin(&admin, &mut store, &owner.user_id, "1357", None).unwrap_err();
    assert!(matches!(err, CoreError::Permission(_)), "{err}");
    // El dueño sí puede cambiar el PIN del administrador
    assert!(ops::change_pin(&owner, &mut store, admin_id, "2468", None).is_ok());
}

// R60: cambiar el PIN de otra persona exige reautenticación reciente
#[test]
fn cambiar_el_pin_de_otro_exige_reautenticacion_reciente() {
    let mut store = Store::open_memory("Caja").unwrap();
    let owner = ops::setup_initial_owner(&mut store, "DUEÑO", None, "8306").unwrap();
    let cajero_res =
        ops::create_user(&owner, &mut store, "Pedro", "PEDRO", "5678", Role::Cashier).unwrap();
    let cajero_id = cajero_res["id"].as_str().unwrap();

    // Misma sesión del dueño, pero sin paso de PIN reciente
    let sin_step_up = Actor::new(&owner.user_id, "DUEÑO", Role::Owner, pos_core::now_ms());
    let err = ops::change_pin(&sin_step_up, &mut store, cajero_id, "7295", None).unwrap_err();
    assert!(matches!(err, CoreError::StepUpRequired), "{err}");
}

// R47: un administrador no puede escalar privilegios creando dueños ni desactivando al dueño
#[test]
fn un_administrador_no_crea_duenos_ni_desactiva_al_dueno() {
    let mut store = Store::open_memory("Caja").unwrap();
    let owner = ops::setup_initial_owner(&mut store, "DUEÑO", None, "8306").unwrap();
    let admin_res =
        ops::create_user(&owner, &mut store, "Ana", "ANA", "4821", Role::Admin).unwrap();
    let admin_id = admin_res["id"].as_str().unwrap().to_string();
    let now = pos_core::now_ms();
    let admin = Actor::new(&admin_id, "ANA", Role::Admin, now).with_step_up(now);

    let creado = ops::create_user(&admin, &mut store, "Luis", "LUIS", "7391", Role::Owner);
    assert!(matches!(creado, Err(CoreError::Permission(_))));
    let baja = ops::set_user_active(&admin, &mut store, &owner.user_id, false);
    assert!(matches!(baja, Err(CoreError::Permission(_))));

    // El administrador sigue pudiendo crear cajeros
    assert!(ops::create_user(&admin, &mut store, "Eva", "EVA", "5173", Role::Cashier).is_ok());
}

// B34, R50, R59, R60
#[test]
fn fixed_clock_bloqueo_por_step_up_expira_a_los_5_minutos_sesion_a_16_min_y_step_up_a_6_min() {
    use pos_core::clock::{Clock, FixedClock};
    use std::sync::Arc;

    let base_time = 1_700_000_000_000i64;
    let clock = Arc::new(FixedClock::new(base_time));
    let mut store = Store::open_memory_with_clock("Caja", clock.clone()).unwrap();

    // 1. Setup y login inicial
    ops::setup_initial_owner(&mut store, "DUEÑO", None, "8306").unwrap();
    let mut actor = ops::login(&mut store, "DUEÑO", "8306", "dev_1").unwrap();
    assert_eq!(actor.session_started_ms, base_time);

    // 2. Probar 5 intentos fallidos en step_up (B34, R50)
    for _ in 0..5 {
        let err = ops::step_up(&mut actor, &store, "9999");
        assert!(
            matches!(err, Err(CoreError::Auth(_))),
            "Esperaba Auth error pero fue: {err:?}"
        );
    }

    // El 6to intento da AccountLocked incluso si el PIN es correcto (R50)
    let err_locked = ops::step_up(&mut actor, &store, "8306");
    assert!(
        matches!(err_locked, Err(CoreError::AccountLocked)),
        "Esperaba AccountLocked tras 5 intentos pero fue: {err_locked:?}"
    );

    // Intentar login también da AccountLocked por el bloqueo activo
    let err_login_locked = ops::login(&mut store, "DUEÑO", "8306", "dev_1");
    assert!(
        matches!(err_login_locked, Err(CoreError::AccountLocked)),
        "Esperaba AccountLocked en login pero fue: {err_login_locked:?}"
    );

    // 3. Avanzar FixedClock 5 minutos + 1 segundo: el bloqueo expira (R50)
    clock.advance(5 * 60 * 1000 + 1000);
    let ok_step_up = ops::step_up(&mut actor, &store, "8306");
    assert!(
        ok_step_up.is_ok(),
        "El step-up debió funcionar tras expirar el bloqueo: {ok_step_up:?}"
    );

    // Inmediatamente después de step_up, operación riesgosa pasa
    assert!(auth::require(&actor, Permission::CancelarVenta, store.clock.now_ms()).is_ok());

    // 4. A los 6 minutos (360 segundos), el step-up ha expirado (R60: timeout <= 60s)
    clock.advance(6 * 60 * 1000);
    let err_step_up_expired =
        auth::require(&actor, Permission::CancelarVenta, store.clock.now_ms());
    assert!(
        matches!(err_step_up_expired, Err(CoreError::StepUpRequired)),
        "Esperaba StepUpRequired a los 6 min pero fue: {err_step_up_expired:?}"
    );

    // Operación no riesgosa como Vender sigue funcionando antes de 15 min
    actor.touch(clock.now_ms());
    assert!(auth::require(&actor, Permission::Vender, store.clock.now_ms()).is_ok());

    // 5. Avanzar FixedClock 16 minutos sin actividad: la sesión expira (R59: timeout 15 min)
    clock.advance(16 * 60 * 1000);
    let err_session_expired = auth::require(&actor, Permission::Vender, store.clock.now_ms());
    assert!(
        matches!(err_session_expired, Err(CoreError::SessionExpired)),
        "Esperaba SessionExpired tras 16 min sin actividad pero fue: {err_session_expired:?}"
    );
}

#[test]
fn today_iso_from_ms_formatea_fechas_correctamente() {
    use pos_core::ops::today_iso_from_ms;
    assert_eq!(today_iso_from_ms(0), "1970-01-01");
    assert_eq!(today_iso_from_ms(1794096000000), "2026-11-08");
}

#[test]
fn el_aviso_de_intentos_restantes_aparece_solo_en_los_dos_ultimos() {
    // R50: el mensaje no revela cuántos intentos quedan hasta que son 2 o menos.
    let mut store = Store::open_memory("Caja").unwrap();
    ops::setup_initial_owner(&mut store, "ADMIN", None, "8306").unwrap();

    let mut mensajes = Vec::new();
    for _ in 0..auth::MAX_FAILED_ATTEMPTS {
        match ops::login(&mut store, "ADMIN", "9999", "dev_1") {
            Err(CoreError::Auth(m)) => mensajes.push(m),
            otro => panic!("se esperaba error de credenciales: {otro:?}"),
        }
    }
    let base = "Usuario o PIN incorrectos.";
    assert_eq!(mensajes[0], base);
    assert_eq!(mensajes[1], base);
    assert_eq!(mensajes[2], format!("{base} Quedan 2 intentos."));
    assert_eq!(mensajes[3], format!("{base} Queda 1 intento."));
    assert_eq!(mensajes[4], base);
}

#[test]
fn un_usuario_inexistente_recibe_el_mismo_mensaje_que_un_pin_malo() {
    let mut store = Store::open_memory("Caja").unwrap();
    ops::setup_initial_owner(&mut store, "ADMIN", None, "8306").unwrap();
    let mut texto = |usuario: &str| match ops::login(&mut store, usuario, "0000", "dev_x") {
        Err(CoreError::Auth(m)) => m,
        otro => panic!("{otro:?}"),
    };
    assert_eq!(texto("FANTASMA"), texto("ADMIN"));
}

#[test]
fn alta_de_usuario_invalida_explica_el_motivo_en_espanol() {
    // R47, R48: nombre y usuario obligatorios y únicos; un admin no crea dueños.
    let mut store = Store::open_memory("Caja").unwrap();
    let owner = ops::setup_initial_owner(&mut store, "ADMIN", None, "8306").unwrap();
    ops::create_user(&owner, &mut store, "Ana", "ana", "4821", Role::Admin).unwrap();
    let mut texto = |actor: &Actor, nombre: &str, usuario: &str, rol: Role| {
        ops::create_user(actor, &mut store, nombre, usuario, "5678", rol)
            .unwrap_err()
            .to_string()
    };

    assert!(texto(&owner, "  ", "pedro", Role::Cashier).contains("nombre es obligatorio"));
    assert!(texto(&owner, "Pedro", "  ", Role::Cashier).contains("usuario es obligatorio"));
    assert!(texto(&owner, "Otra Ana", "ANA", Role::Cashier)
        .contains("Ya existe un usuario con el nombre de usuario ANA"));

    let admin = Actor::new("usr-admin", "ANA", Role::Admin, pos_core::now_ms())
        .with_step_up(pos_core::now_ms());
    assert!(texto(&admin, "Jefe", "jefe", Role::Owner).contains("dueño"));
}
