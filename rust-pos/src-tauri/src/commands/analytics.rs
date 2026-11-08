//! Dashboard, insights, temporadas y datos demo de un año (T7.7). La lógica vive en `pos-core`.

use pos_core::queries::{self, DashboardData, Insight, Period, SeasonProfile};
use pos_core::Permission;

use super::prelude::*;
use super::require_permission;

#[tauri::command]
pub(crate) fn dashboard(
    state: State<'_, Arc<AppState>>,
    period: String,
) -> Result<DashboardData, String> {
    let actor = current_actor(&state)?;
    let store = lock(&state.store);
    let now = store.clock.now_ms();
    pos_core::auth::require(&actor, Permission::Vender, now).map_err(|e| e.to_string())?;
    let period = Period::parse(&period).map_err(|e| e.to_string())?;
    let profit = actor.can(Permission::VerReportes);
    queries::dashboard(&store.conn, period, now, profit).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn insights(state: State<'_, Arc<AppState>>, days: i64) -> Result<Vec<Insight>, String> {
    require_permission(&state, Permission::VerInsights)?;
    let store = lock(&state.store);
    let days = days.clamp(7, 365);
    queries::all_insights(&store.conn, days, store.clock.now_ms()).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn seasons(state: State<'_, Arc<AppState>>) -> Result<SeasonProfile, String> {
    require_permission(&state, Permission::VerInsights)?;
    let store = lock(&state.store);
    queries::season_profile(&store.conn, store.clock.now_ms()).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn seed_demo_year(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    require_permission(&state, Permission::GestionarUsuarios)?;
    let mut store = lock(&state.store);
    let r = pos_core::seed_year::seed_demo_year(&mut store, 365, 1).map_err(|e| e.to_string())?;
    Ok(json!({ "sales": r.sales, "restocks": r.restocks, "expenses": r.expenses }))
}
