//! Operaciones de usuarios, autenticación y sesiones (R47–R50, R59, R60, R64).

use rusqlite::params;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::{
    self, format_pin_hash, hash_pin, validate_pin, verify_pin, Actor, Permission, Role,
};
use crate::error::{CoreError, Result};
use crate::events::payloads::{
    AuthSessionStartedPayload, UserCreatedPayload, UserDeactivatedPayload, UserPinChangedPayload,
    UserUpdatedPayload,
};
use crate::events::{EventKind, NewEvent};
use crate::queries::users as user_queries;
use crate::store::Store;
use crate::text;

/// Configuración inicial en el primer arranque: crea el dueño inicial con su PIN elegido (R47, R50).
pub fn setup_initial_owner(
    store: &mut Store,
    name: &str,
    username: Option<&str>,
    pin: &str,
) -> Result<Actor> {
    if !user_queries::needs_initial_setup(&store.conn)? {
        return Err(CoreError::Auth(
            "Ya existe un administrador o dueño configurado.".into(),
        ));
    }
    validate_pin(pin)?;

    let clean_name = text::upper(name);
    if clean_name.is_empty() {
        return Err(CoreError::Auth("El nombre es obligatorio.".into()));
    }
    let uname = username
        .map(text::upper)
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| clean_name.clone());

    let user_id = Uuid::now_v7().to_string();
    let (digest, salt) = hash_pin(pin, None);
    let pin_hash = format_pin_hash(&digest, &salt);
    let now = store.clock.now_ms();

    let session_id = Uuid::now_v7().to_string();
    store.emit_batch(
        Some(&user_id),
        vec![
            NewEvent {
                kind: EventKind::UserCreated.into(),
                payload: serde_json::to_value(UserCreatedPayload {
                    user_id: user_id.clone(),
                    name: clean_name.clone(),
                    username: uname.clone(),
                    role: "owner".to_string(),
                    pin_hash: pin_hash.clone(),
                    active: true,
                    created_at: now,
                })?,
            },
            NewEvent {
                kind: EventKind::AuthSessionStarted.into(),
                payload: serde_json::to_value(AuthSessionStartedPayload {
                    session_id,
                    user_id: user_id.clone(),
                    device_id: store.device_id.clone(),
                    started_at: now,
                    method: "pin".to_string(),
                })?,
            },
        ],
    )?;

    let actor = Actor::new(user_id, clean_name, Role::Owner, now).with_step_up(now);
    Ok(actor)
}

/// Da de alta a un usuario nuevo en la caja (R47, R48).
pub fn create_user(
    actor: &Actor,
    store: &mut Store,
    name: &str,
    username: &str,
    pin: &str,
    role: Role,
) -> Result<Value> {
    auth::require(actor, Permission::GestionarUsuarios)?;
    // Un administrador no puede crear dueños: se daría a sí mismo el control total.
    if role == Role::Owner && actor.role != Role::Owner {
        return Err(CoreError::Permission(
            "Sólo el dueño puede crear otro dueño.".into(),
        ));
    }
    validate_pin(pin)?;

    let clean_name = text::upper(name);
    if clean_name.is_empty() {
        return Err(CoreError::Auth("El nombre es obligatorio.".into()));
    }
    let uname = text::upper(username);
    if uname.is_empty() {
        return Err(CoreError::Auth(
            "El nombre de usuario es obligatorio.".into(),
        ));
    }

    let clash: i64 = store.conn.query_row(
        "SELECT COUNT(*) FROM users WHERE username = ?1",
        params![uname],
        |r| r.get(0),
    )?;
    if clash > 0 {
        return Err(CoreError::Auth(format!(
            "Ya existe un usuario con el nombre de usuario {uname}."
        )));
    }

    let user_id = Uuid::now_v7().to_string();
    let (digest, salt) = hash_pin(pin, None);
    let pin_hash = format_pin_hash(&digest, &salt);
    let now = store.clock.now_ms();

    store.emit_batch(
        Some(&actor.user_id),
        vec![NewEvent {
            kind: EventKind::UserCreated.into(),
            payload: serde_json::to_value(UserCreatedPayload {
                user_id: user_id.clone(),
                name: clean_name.clone(),
                username: uname.clone(),
                role: role.as_str().to_string(),
                pin_hash: pin_hash.clone(),
                active: true,
                created_at: now,
            })?,
        }],
    )?;

    Ok(json!({"id": user_id, "username": uname}))
}

/// Cambia el PIN de un usuario. Un administrador puede cambiar cualquier PIN;
/// los demás sólo el propio previa confirmación del actual.
pub fn change_pin(
    actor: &Actor,
    store: &mut Store,
    target_user_id: &str,
    new_pin: &str,
    current_pin: Option<&str>,
) -> Result<Value> {
    validate_pin(new_pin)?;

    let is_self = actor.user_id == target_user_id;
    if !is_self && !actor.is_admin() {
        return Err(CoreError::Permission(
            "Sólo un administrador puede cambiar el PIN de otro usuario.".into(),
        ));
    }

    let user = user_queries::get_user_by_id(&store.conn, target_user_id)?
        .ok_or_else(|| CoreError::Auth("El usuario ya no existe.".into()))?;

    if !is_self {
        // R47, R60: cambiar el PIN de otra persona es administración y pide reautenticación reciente.
        auth::require(actor, Permission::GestionarUsuarios)?;
        // Un administrador no puede quedarse con la cuenta del dueño ni de otro administrador.
        let target_role = user.role.parse::<Role>().unwrap_or(Role::Cashier);
        if target_role != Role::Cashier && actor.role != Role::Owner {
            return Err(CoreError::Permission(
                "Sólo el dueño puede cambiar el PIN de un dueño o de un administrador.".into(),
            ));
        }
    }

    if is_self && !actor.is_admin() {
        let cp =
            current_pin.ok_or_else(|| CoreError::Auth("El PIN actual no es correcto.".into()))?;
        if !verify_pin(cp, &user.pin_hash) {
            return Err(CoreError::Auth("El PIN actual no es correcto.".into()));
        }
    }

    let (digest, salt) = hash_pin(new_pin, None);
    let pin_hash = format_pin_hash(&digest, &salt);

    store.emit_batch(
        Some(&actor.user_id),
        vec![NewEvent {
            kind: EventKind::UserPinChanged.into(),
            payload: serde_json::to_value(UserPinChangedPayload {
                user_id: target_user_id.to_string(),
                pin_hash,
            })?,
        }],
    )?;

    Ok(json!({"ok": true}))
}

/// Activa o desactiva a un usuario. Prohíbe desactivar al último administrador (R47).
pub fn set_user_active(
    actor: &Actor,
    store: &mut Store,
    target_user_id: &str,
    active: bool,
) -> Result<Value> {
    auth::require(actor, Permission::GestionarUsuarios)?;

    let user = user_queries::get_user_by_id(&store.conn, target_user_id)?
        .ok_or_else(|| CoreError::Auth("El usuario ya no existe.".into()))?;

    // Un administrador no puede dejar fuera al dueño.
    let target_is_owner = user.role.parse::<Role>() == Ok(Role::Owner);
    if target_is_owner && !active && actor.role != Role::Owner {
        return Err(CoreError::Permission(
            "Sólo el dueño puede desactivar a un dueño.".into(),
        ));
    }

    let is_admin = matches!(
        user.role.as_str(),
        "owner" | "admin" | "dueño" | "administrador"
    );
    if is_admin && !active {
        let admins = user_queries::active_admin_count(&store.conn)?;
        if admins <= 1 {
            return Err(CoreError::Auth(
                "No es posible desactivar al único administrador: nadie podría volver a entrar."
                    .into(),
            ));
        }
    }

    let mut events = vec![NewEvent {
        kind: EventKind::UserUpdated.into(),
        payload: serde_json::to_value(UserUpdatedPayload {
            user_id: target_user_id.to_string(),
            name: None,
            username: None,
            role: None,
            active: Some(active),
        })?,
    }];

    if !active {
        events.push(NewEvent {
            kind: EventKind::UserDeactivated.into(),
            payload: serde_json::to_value(UserDeactivatedPayload {
                user_id: target_user_id.to_string(),
                reason: Some("Desactivado por administración".to_string()),
            })?,
        });
    }

    store.emit_batch(Some(&actor.user_id), events)?;
    Ok(json!({"ok": true}))
}

/// Inicio de sesión con usuario y PIN. Aplica bloqueo por fuerza bruta (R50)
/// y emite `auth.session_started` (R64).
pub fn login(store: &mut Store, username: &str, pin: &str, device_id: &str) -> Result<Actor> {
    let uname = text::upper(username);
    let now = store.clock.now_ms();

    let failures = auth::recent_failures(&store.conn, &uname, now)?;
    if failures >= auth::MAX_FAILED_ATTEMPTS {
        return Err(CoreError::AccountLocked);
    }

    let user = user_queries::get_user_by_username(&store.conn, &uname)?;
    let valid_user = match user {
        Some(u) if u.active && verify_pin(pin, &u.pin_hash) => Some(u),
        _ => None,
    };

    let Some(u) = valid_user else {
        auth::record_login_attempt(&store.conn, &uname, false, now)?;
        let remaining = auth::MAX_FAILED_ATTEMPTS - failures - 1;
        if remaining > 0 && remaining <= 2 {
            return Err(CoreError::Auth(format!(
                "Usuario o PIN incorrectos. Quedan {remaining} intentos."
            )));
        }
        return Err(CoreError::Auth("Usuario o PIN incorrectos.".into()));
    };

    auth::clear_failures(&store.conn, &uname)?;
    start_session(store, u, device_id, "pin")
}

/// Inicio de sesión con el sensor del teléfono (R59–R61). Quien llama ya verificó el sensor con el sistema
/// operativo; aquí se comprueba que el atajo esté activo en este equipo y que la cuenta siga activa.
pub fn login_with_sensor(store: &mut Store, user_id: &str, device_id: &str) -> Result<Actor> {
    crate::biometric::ensure_can_try(store, user_id)?;
    let user = user_queries::get_user_by_id(&store.conn, user_id)?
        .filter(|u| u.active)
        .ok_or_else(|| CoreError::Auth("Usuario o PIN incorrectos.".into()))?;
    let actor = start_session(store, user, device_id, "sensor")?;
    crate::biometric::reset_failures(store, &actor.user_id)?;
    Ok(actor)
}

/// Emite `auth.session_started` (R64) y arma el actor. `method` deja constancia de cómo entró: PIN o sensor.
fn start_session(
    store: &mut Store,
    u: user_queries::UserRow,
    device_id: &str,
    method: &str,
) -> Result<Actor> {
    let now = store.clock.now_ms();
    let role = u.role.parse::<Role>().unwrap_or(Role::Cashier);
    let session_id = Uuid::now_v7().to_string();

    store.emit_batch(
        Some(&u.id),
        vec![NewEvent {
            kind: EventKind::AuthSessionStarted.into(),
            payload: serde_json::to_value(AuthSessionStartedPayload {
                session_id,
                user_id: u.id.clone(),
                device_id: device_id.to_string(),
                started_at: now,
                method: method.to_string(),
            })?,
        }],
    )?;

    Ok(Actor::new(u.id, u.name, role, now))
}

/// Reautenticación para operaciones riesgosas (R60).
pub fn step_up(actor: &mut Actor, store: &Store, pin: &str) -> Result<()> {
    let user = user_queries::get_user_by_id(&store.conn, &actor.user_id)?
        .ok_or_else(|| CoreError::Auth("El usuario ya no existe.".into()))?;

    if !verify_pin(pin, &user.pin_hash) {
        return Err(CoreError::Auth("PIN incorrecto.".into()));
    }

    actor.renew_step_up(store.clock.now_ms());
    Ok(())
}
