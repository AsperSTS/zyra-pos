//! Comandos de autenticación y sesiones.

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
pub(crate) async fn initial_setup(
    state: State<'_, Arc<AppState>>,
    input: ops::InitialSetupInput,
) -> Result<dto::AuthUser, AppError> {
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || do_initial_setup(&st, input))
        .await
        .map_err(|e| AppError::internal(e.to_string()))?
}

fn do_initial_setup(
    state: &AppState,
    input: ops::InitialSetupInput,
) -> Result<dto::AuthUser, AppError> {
    let mut store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    let wants_demo = input.seed_demo_data == Some(true);
    let actor = ops::setup_business(&mut store, input)?;
    if wants_demo {
        seed::seed_demo(&mut store)?;
    }
    *lock(&state.current_actor) = Some(actor.clone());
    Ok(dto::AuthUser::new(
        actor.user_id.clone(),
        actor.name,
        actor.user_id,
        actor.role.as_str().into(),
    ))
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
    Ok(users
        .into_iter()
        .filter(|u| u.active)
        .map(|u| dto::AuthUser::new(u.id, u.name, u.username, u.role))
        .collect())
}

#[tauri::command]
pub(crate) async fn login(
    state: State<'_, Arc<AppState>>,
    username: String,
    pin: String,
) -> Result<dto::AuthUser, AppError> {
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || do_login(&st, &username, &pin))
        .await
        .map_err(|e| AppError::new("internal", e.to_string()))?
}

fn do_login(state: &AppState, username: &str, pin: &str) -> Result<dto::AuthUser, AppError> {
    let mut store = lock(&state.store);
    let device_id = store.device_id.clone();
    let actor = ops::login(&mut store, username, pin, &device_id)?;
    open_session(state, &store, actor)
}

pub(crate) fn open_session(
    state: &AppState,
    store: &Store,
    actor: Actor,
) -> Result<dto::AuthUser, AppError> {
    let user = queries::get_user_by_id(&store.conn, &actor.user_id)?
        .ok_or_else(|| AppError::new("user_not_found", "Usuario no encontrado."))?;
    pos_core::biometric::reset_failures(store, &user.id)?;
    *lock(&state.current_actor) = Some(actor.with_step_up(store.clock.now_ms()));
    Ok(dto::AuthUser::new(
        user.id,
        user.name,
        user.username,
        user.role,
    ))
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
    do_current_session(&state)
}

fn do_current_session(state: &AppState) -> Result<Option<dto::AuthUser>, AppError> {
    let now = lock(&state.store).clock.now_ms();
    let guard = lock(&state.current_actor);
    let Some(actor) = guard.as_ref() else {
        return Ok(None);
    };
    if now.saturating_sub(actor.last_seen_ms) > pos_core::auth::SESSION_TIMEOUT_MS {
        return Ok(None);
    }
    Ok(Some(dto::AuthUser::new(
        actor.user_id.clone(),
        actor.name.clone(),
        actor.user_id.clone(),
        actor.role.as_str().into(),
    )))
}

#[tauri::command]
pub(crate) async fn reauth_step_up(
    state: State<'_, Arc<AppState>>,
    pin: String,
) -> Result<(), AppError> {
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || do_reauth_step_up(&st, &pin))
        .await
        .map_err(|e| AppError::internal(e.to_string()))?
}

fn do_reauth_step_up(state: &AppState, pin: &str) -> Result<(), AppError> {
    let store = state
        .store
        .lock()
        .map_err(|e| AppError::internal(e.to_string()))?;
    let mut guard = lock(&state.current_actor);
    reauth_step_up_inner(&mut guard, &store, pin)
}

fn reauth_step_up_inner(
    guard: &mut Option<Actor>,
    store: &Store,
    pin: &str,
) -> Result<(), AppError> {
    let actor = guard
        .as_mut()
        .ok_or_else(|| AppError::new("unauthorized", "Inicie sesión primero."))?;
    let now = store.clock.now_ms();
    pos_core::auth::verify_user_pin_with_lockout(
        &store.conn,
        &actor.user_id,
        pin,
        &store.device_id,
        now,
    )?;
    actor.renew_step_up(now);
    actor.touch(now);
    Ok(())
}
