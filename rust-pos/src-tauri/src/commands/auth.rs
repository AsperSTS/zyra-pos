//! Comandos de auth.

use super::prelude::*;

#[tauri::command]
pub(crate) fn needs_initial_setup(state: State<'_, Arc<AppState>>) -> Result<bool, AppError> {
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    Ok(queries::needs_initial_setup(&store.conn)?)
}

#[tauri::command]
pub(crate) fn initial_setup(
    state: State<'_, Arc<AppState>>,
    input: ops::InitialSetupInput,
) -> Result<dto::AuthUser, AppError> {
    let mut store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    let actor = ops::setup_business(&mut store, input)?;
    *lock(&state.current_actor) = Some(actor.clone());
    Ok(dto::AuthUser {
        id: actor.user_id.clone(),
        name: actor.name.clone(),
        username: actor.user_id.clone(),
        role: actor.role.as_str().to_string(),
    })
}

#[tauri::command]
pub(crate) fn list_login_users(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<dto::AuthUser>, AppError> {
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    let users = queries::list_users(&store.conn)?;
    let list = users
        .into_iter()
        .filter(|u| u.active)
        .map(|u| dto::AuthUser {
            id: u.id,
            name: u.name,
            username: u.username,
            role: u.role,
        })
        .collect();
    Ok(list)
}

#[tauri::command]
pub(crate) fn login(
    state: State<'_, Arc<AppState>>,
    username: String,
    pin: String,
) -> Result<dto::AuthUser, AppError> {
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    let now = pos_core::now_ms();
    pos_core::auth::ensure_login_attempts_table(&store.conn)?;

    // R50: verificar bloqueo por intentos fallidos
    let failures = pos_core::auth::recent_failures(&store.conn, &username, now)?;
    if failures >= 5 {
        return Err(AppError::new(
            "account_locked",
            "Cuenta bloqueada temporalmente por 5 intentos fallidos. Espere 5 minutos.",
        ));
    }

    let user = queries::get_user_by_username(&store.conn, &username)?
        .or_else(|| {
            queries::get_user_by_id(&store.conn, &username)
                .ok()
                .flatten()
        })
        .ok_or_else(|| AppError::new("user_not_found", "Usuario no encontrado."))?;

    if !user.active {
        return Err(AppError::new(
            "account_inactive",
            "La cuenta se encuentra inactiva.",
        ));
    }

    if !pos_core::auth::verify_pin(&pin, &user.pin_hash) {
        let _ = pos_core::auth::record_login_attempt(&store.conn, &user.username, false, now);
        return Err(AppError::new("invalid_pin", "PIN incorrecto."));
    }

    let _ = pos_core::auth::record_login_attempt(&store.conn, &user.username, true, now);
    let role = match user.role.to_lowercase().as_str() {
        "owner" | "dueño" => pos_core::auth::Role::Owner,
        "admin" | "administrador" => pos_core::auth::Role::Admin,
        _ => pos_core::auth::Role::Cashier,
    };
    let actor = Actor::new(&user.id, &user.name, role, now).with_step_up(now);
    *lock(&state.current_actor) = Some(actor);

    Ok(dto::AuthUser {
        id: user.id,
        name: user.name,
        username: user.username,
        role: user.role,
    })
}

#[tauri::command]
pub(crate) fn logout(state: State<'_, Arc<AppState>>) -> Result<(), AppError> {
    *lock(&state.current_actor) = None;
    Ok(())
}

#[tauri::command]
pub(crate) fn current_session(
    state: State<'_, Arc<AppState>>,
) -> Result<Option<dto::AuthUser>, AppError> {
    let guard = lock(&state.current_actor);
    let now = pos_core::now_ms();
    if let Some(actor) = guard.as_ref() {
        if now.saturating_sub(actor.last_seen_ms) > pos_core::auth::SESSION_TIMEOUT_MS {
            return Ok(None);
        }
        return Ok(Some(dto::AuthUser {
            id: actor.user_id.clone(),
            name: actor.name.clone(),
            username: actor.user_id.clone(),
            role: actor.role.as_str().to_string(),
        }));
    }
    Ok(None)
}

#[tauri::command]
pub(crate) fn reauth_step_up(state: State<'_, Arc<AppState>>, pin: String) -> Result<(), AppError> {
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    let mut guard = lock(&state.current_actor);
    let actor = guard
        .as_mut()
        .ok_or_else(|| AppError::new("unauthorized", "Inicie sesión primero."))?;
    let user = queries::get_user_by_id(&store.conn, &actor.user_id)?
        .ok_or_else(|| AppError::new("user_not_found", "Usuario no encontrado."))?;

    if !pos_core::auth::verify_pin(&pin, &user.pin_hash) {
        return Err(AppError::new(
            "invalid_pin",
            "PIN de reautenticación incorrecto.",
        ));
    }

    let now = pos_core::now_ms();
    actor.renew_step_up(now);
    actor.touch(now);
    Ok(())
}
