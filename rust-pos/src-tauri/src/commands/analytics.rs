//! Dashboard, insights, temporadas y datos demo de un año (T7.7). La lógica vive en `pos-core`.

use pos_core::queries::{
    self, DashboardData, FinanceAnalysis, ForecastAnalysis, Insight, Period, ProductsAnalysis,
    SalesAnalysis, SeasonProfile, StockAnalysis,
};
use pos_core::Permission;

use super::prelude::*;
use super::require_permission;

#[tauri::command]
pub(crate) fn dashboard(
    state: State<'_, Arc<AppState>>,
    period: String,
    at: Option<i64>,
) -> Result<DashboardData, String> {
    let actor = current_actor(&state)?;
    dashboard_at(&lock(&state.store), &actor, &period, at).map_err(|e| e.to_string())
}

/// Panel del periodo pedido. `at` lo ancla a un mes o año pasado (nunca más allá de ahora);
/// sin él, el periodo termina ahora. La utilidad solo va con permiso de reportes.
fn dashboard_at(
    store: &pos_core::Store,
    actor: &pos_core::Actor,
    period: &str,
    at: Option<i64>,
) -> pos_core::Result<DashboardData> {
    let now = store.clock.now_ms();
    pos_core::auth::require(actor, Permission::Vender, now)?;
    let at = at.map_or(now, |chosen| chosen.min(now));
    let profit = actor.can(Permission::VerReportes);
    queries::dashboard(&store.conn, Period::parse(period)?, at, profit)
}

/// Meses con ventas, para elegir en pantalla un mes o un año concreto.
#[tauri::command]
pub(crate) fn sales_months(state: State<'_, Arc<AppState>>) -> Result<Vec<Value>, String> {
    require_permission(&state, Permission::Vender)?;
    let store = lock(&state.store);
    queries::sales_months(&store.conn).map_err(|e| e.to_string())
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

/// Rango `[from, to)` de un análisis: el que pidió la pantalla, sin pasar de ahora.
fn analysis_range(store: &pos_core::Store, from: i64, to: i64) -> (i64, i64) {
    let to = to.min(store.clock.now_ms() + 1).max(0);
    (from.clamp(0, to), to)
}

#[tauri::command]
pub(crate) fn analysis_sales(
    state: State<'_, Arc<AppState>>,
    from: i64,
    to: i64,
) -> Result<SalesAnalysis, String> {
    require_permission(&state, Permission::VerReportes)?;
    let store = lock(&state.store);
    let (from, to) = analysis_range(&store, from, to);
    queries::sales_analysis(&store.conn, from, to, store.clock.now_ms()).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn analysis_finance(
    state: State<'_, Arc<AppState>>,
    from: i64,
    to: i64,
) -> Result<FinanceAnalysis, String> {
    require_permission(&state, Permission::VerReportes)?;
    let store = lock(&state.store);
    let (from, to) = analysis_range(&store, from, to);
    queries::finance_analysis(&store.conn, from, to, store.clock.now_ms())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn analysis_products(
    state: State<'_, Arc<AppState>>,
    from: i64,
    to: i64,
) -> Result<ProductsAnalysis, String> {
    require_permission(&state, Permission::VerReportes)?;
    let store = lock(&state.store);
    let (from, to) = analysis_range(&store, from, to);
    queries::products_analysis(&store.conn, from, to).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn analysis_stock(state: State<'_, Arc<AppState>>) -> Result<StockAnalysis, String> {
    require_permission(&state, Permission::VerReportes)?;
    let store = lock(&state.store);
    queries::stock_analysis(&store.conn, store.clock.now_ms()).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn analysis_forecast(
    state: State<'_, Arc<AppState>>,
) -> Result<ForecastAnalysis, String> {
    require_permission(&state, Permission::VerReportes)?;
    let store = lock(&state.store);
    queries::forecast_analysis(&store.conn, store.clock.now_ms()).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn seed_demo_year(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    require_permission(&state, Permission::GestionarUsuarios)?;
    let mut store = lock(&state.store);
    let r = pos_core::seed_year::seed_demo_year(&mut store, 365, 1).map_err(|e| e.to_string())?;
    Ok(json!({ "sales": r.sales, "restocks": r.restocks, "expenses": r.expenses }))
}
