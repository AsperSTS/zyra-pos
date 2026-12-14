//! Comandos de Tauri, uno por archivo según el dominio. Cada comando deserializa,
//! llama a `pos-core` y mapea el error; las reglas de negocio viven en el núcleo.

pub mod analytics;
pub mod auth;
pub mod biometric;
pub mod cash;
pub mod catalog;
pub mod customers;
pub mod drive;
pub mod import_table;
pub mod pairing;
pub mod printing;
pub mod sales;
pub mod sync;
pub mod system;

/// Importaciones comunes a todos los archivos de comandos.
pub(crate) mod prelude {
    #![allow(unused_imports)]
    pub(crate) use std::path::PathBuf;
    pub(crate) use std::sync::mpsc::{self, Receiver};
    pub(crate) use std::sync::{Arc, Mutex};
    pub(crate) use std::time::Duration;

    pub(crate) use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    pub(crate) use pos_core::now_ms;
    pub(crate) use pos_core::ops::{
        self, AdjustStockInput, CustomerInput, LossStockInput, ProductInput, ReceiveStockInput,
        SaleInput,
    };
    pub(crate) use pos_core::{dto, queries, seed, Actor, Store};
    pub(crate) use rusqlite::{params, Connection};
    pub(crate) use serde::Deserialize;
    pub(crate) use serde_json::{json, Value};
    pub(crate) use tauri::{Emitter, Manager, State};

    pub(crate) use super::current_actor;
    pub(crate) use crate::error::AppError;
    pub(crate) use crate::peers::{paired_peer_ids, remember_address, upsert_peer};
    pub(crate) use crate::state::{lock, notify_data_changed, AppState, SyncTrigger};
    pub(crate) use crate::sync::*;
    pub(crate) use crate::{compat, discovery, labels, link, printer, security, server};
}

use crate::state::{lock, AppState};
use pos_core::Actor;

/// Usuario autenticado en esta terminal. Cada uso renueva la ventana de inactividad (R59).
/// Sin sesión, o con la sesión vencida, devuelve `SessionExpired`: nunca un actor con privilegios.
pub(crate) fn current_actor(state: &AppState) -> Result<Actor, pos_core::CoreError> {
    let now = lock(&state.store).clock.now_ms();
    let mut guard = lock(&state.current_actor);
    match guard.as_mut() {
        Some(actor)
            if now.saturating_sub(actor.last_seen_ms) <= pos_core::auth::SESSION_TIMEOUT_MS =>
        {
            actor.touch(now);
            Ok(actor.clone())
        }
        _ => Err(pos_core::CoreError::SessionExpired),
    }
}

/// Lista de todos los comandos que la interfaz puede invocar.
pub fn register() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        system::bootstrap,
        auth::needs_initial_setup,
        auth::initial_setup,
        auth::list_login_users,
        auth::login,
        auth::logout,
        auth::current_session,
        auth::reauth_step_up,
        biometric::biometric_status,
        biometric::enable_biometric,
        biometric::disable_biometric,
        biometric::login_biometric,
        biometric::reauth_biometric,
        catalog::list_products,
        catalog::find_product,
        catalog::matches_by_code,
        catalog::list_code_conflicts,
        catalog::inventory_summary,
        catalog::resolve_code_conflict,
        catalog::list_units,
        catalog::save_product,
        catalog::add_stock,
        catalog::receive_stock,
        catalog::loss_stock,
        catalog::adjust_stock,
        catalog::change_price,
        catalog::cancel_pending_price,
        catalog::list_stock_moves,
        catalog::list_price_changes,
        sales::create_sale,
        sales::cancel_sale,
        sales::quote_cart,
        sales::save_pending_cart,
        sales::get_pending_cart,
        sales::list_sales,
        sales::get_sale,
        sales::get_sale_for_return,
        sales::register_refund,
        sales::list_refunds,
        sales::list_orders,
        sales::get_order,
        sales::list_orders_due_today,
        sales::create_order,
        sales::add_order_deposit,
        sales::mark_order_ready,
        sales::deliver_order,
        sales::cancel_order,
        sales::list_promotions,
        sales::create_promotion,
        sales::end_promotion,
        sales::delete_promotion,
        sales::set_customer_special_price,
        customers::list_customers,
        customers::save_customer,
        customers::add_payment,
        cash::cash_status,
        cash::list_cash_closes,
        cash::combined_cash_status,
        cash::open_cash,
        cash::close_cash,
        cash::add_cash_move,
        cash::add_expense,
        cash::report,
        customers::list_loans,
        customers::loan_detail,
        customers::loan_totals,
        customers::grant_loan,
        customers::add_loan_payment,
        sync::sync_status,
        pairing::start_pairing,
        pairing::pair_with,
        pairing::remove_peer,
        pairing::revoke_device,
        pairing::list_quarantine,
        pairing::resolve_quarantine,
        sync::sync_now,
        sync::trigger_sync_all,
        system::export_backup,
        import_table::import_table_preview,
        import_table::import_table_apply,
        analytics::dashboard,
        analytics::insights,
        analytics::sales_months,
        analytics::seasons,
        analytics::analysis_sales,
        analytics::analysis_finance,
        analytics::analysis_products,
        analytics::analysis_stock,
        analytics::analysis_forecast,
        analytics::seed_demo_year,
        drive::drive_status,
        drive::drive_configure,
        drive::drive_connect,
        drive::drive_disconnect,
        drive::drive_backup_now,
        system::seed_demo_data,
        system::rebuild_projections,
        system::debug_state,
        system::import_eleventa,
        sync::rename_device,
        sync::current_link,
        system::check_compatibility,
        printing::print_ticket,
        printing::get_printer_settings,
        printing::save_printer_settings,
        printing::test_printer,
        printing::print_sale_ticket,
        printing::open_cash_drawer,
        catalog::assign_internal_ean13,
        printing::get_available_label_layouts,
        printing::generate_labels_pdf,
        printing::generate_code_sheet_pdf,
        printing::save_and_reveal_pdf,
    ]
}

/// Exige sesión vigente (y la renueva). Para lecturas de datos del negocio.
pub(crate) fn require_session(state: &AppState) -> Result<(), pos_core::CoreError> {
    current_actor(state).map(|_| ())
}

/// Igual que `require_permission`, para comandos cuyo error es `AppError` (conserva el código estable).
pub(crate) fn authorize(
    state: &AppState,
    permission: pos_core::Permission,
) -> Result<(), pos_core::CoreError> {
    let actor = current_actor(state)?;
    let now = lock(&state.store).clock.now_ms();
    pos_core::auth::require(&actor, permission, now)
}

/// Exige sesión vigente y el permiso dado (R47, R59). Para comandos que devuelven `String` como error.
pub(crate) fn require_permission(
    state: &AppState,
    permission: pos_core::Permission,
) -> Result<(), String> {
    let actor = current_actor(state).map_err(|e| e.to_string())?;
    let now = lock(&state.store).clock.now_ms();
    pos_core::auth::require(&actor, permission, now).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pos_core::auth::SESSION_TIMEOUT_MS;
    use pos_core::{Role, Store};
    use std::path::PathBuf;
    use std::sync::mpsc;

    fn estado() -> AppState {
        let store = Store::open_memory("sesion").unwrap();
        let (tx, _rx) = mpsc::channel();
        AppState::new(store, PathBuf::new(), 0, tx)
    }

    fn cajero(last_seen_ms: i64) -> Actor {
        let mut actor = Actor::system();
        actor.user_id = "usr_cajero".into();
        actor.role = Role::Cashier;
        actor.last_seen_ms = last_seen_ms;
        actor
    }

    // R59, R64
    #[test]
    fn sin_sesion_no_se_asume_ningun_actor() {
        let state = estado();
        assert!(matches!(
            current_actor(&state),
            Err(pos_core::CoreError::SessionExpired)
        ));
    }

    // R59: la sesión vencida nunca se convierte en dueño del sistema
    #[test]
    fn sesion_vencida_se_rechaza_en_lugar_de_dar_privilegios() {
        let state = estado();
        let vieja = pos_core::now_ms() - SESSION_TIMEOUT_MS - 1_000;
        *lock(&state.current_actor) = Some(cajero(vieja));
        assert!(matches!(
            current_actor(&state),
            Err(pos_core::CoreError::SessionExpired)
        ));
    }

    // R59: la ventana de inactividad es deslizante
    #[test]
    fn sesion_vigente_conserva_su_rol_y_renueva_la_ventana() {
        let state = estado();
        let casi_vencida = pos_core::now_ms() - SESSION_TIMEOUT_MS + 5_000;
        *lock(&state.current_actor) = Some(cajero(casi_vencida));
        let actor = current_actor(&state).unwrap();
        assert_eq!(actor.role, Role::Cashier);
        assert!(actor.last_seen_ms > casi_vencida);
        assert!(current_actor(&state).is_ok());
    }

    // R47: el cajero no ve utilidades ni configura equipos
    #[test]
    fn el_cajero_no_pasa_los_comandos_de_administracion() {
        let state = estado();
        *lock(&state.current_actor) = Some(cajero(pos_core::now_ms()));
        for permiso in [
            pos_core::Permission::VerReportes,
            pos_core::Permission::VerCortes,
            pos_core::Permission::Configuracion,
        ] {
            assert!(require_permission(&state, permiso).is_err(), "{permiso:?}");
        }
        assert!(require_permission(&state, pos_core::Permission::Vender).is_ok());
    }

    #[test]
    fn el_dueno_pasa_los_comandos_de_administracion() {
        let state = estado();
        *lock(&state.current_actor) = Some(Actor::system());
        assert!(require_permission(&state, pos_core::Permission::VerReportes).is_ok());
        assert!(require_permission(&state, pos_core::Permission::Configuracion).is_ok());
    }

    /// Comandos que se pueden usar sin sesión o que validan la sesión por su cuenta.
    /// Cualquier comando nuevo que no esté aquí debe exigir sesión o permiso.
    const SIN_SESION: &[&str] = &[
        // Flujo de entrada: todavía no hay sesión.
        "needs_initial_setup",
        "initial_setup",
        "list_login_users",
        "login",
        "logout",
        "current_session",
        // Valida la sesión por su cuenta (necesita el actor para renovar el paso de PIN).
        "reauth_step_up",
        // Antes del PIN la pantalla de acceso pregunta si hay sensor; el sensor mismo valida (R59–R61).
        "biometric_status",
        "login_biometric",
        // Un teléfono nuevo se empareja antes de tener usuarios; la clave sale del QR del otro equipo.
        "pair_with",
        // No leen ni escriben datos del negocio.
        "get_available_label_layouts",
        "check_compatibility",
        "current_link",
        "trigger_sync_all",
        "sync_now",
    ];

    // R47, R59: ningún comando de datos queda sin validar la sesión
    #[test]
    fn todo_comando_exige_sesion_o_esta_en_la_lista_de_excepciones() {
        let fuentes = [
            include_str!("auth.rs"),
            include_str!("biometric.rs"),
            include_str!("cash.rs"),
            include_str!("catalog.rs"),
            include_str!("customers.rs"),
            include_str!("pairing.rs"),
            include_str!("printing.rs"),
            include_str!("sales.rs"),
            include_str!("sync.rs"),
            include_str!("system.rs"),
        ];
        let marcas = [
            "current_actor(",
            "require_session(",
            "require_permission(",
            "authorize(",
        ];
        let mut sin_validar = Vec::new();
        for fuente in fuentes {
            for bloque in fuente.split("#[tauri::command]").skip(1) {
                let nombre = bloque
                    .split("fn ")
                    .nth(1)
                    .and_then(|r| r.split('(').next())
                    .unwrap_or("?")
                    .trim()
                    .to_string();
                // El cuerpo llega hasta el siguiente comando; basta con buscar la marca.
                if !marcas.iter().any(|m| bloque.contains(m))
                    && !SIN_SESION.contains(&nombre.as_str())
                {
                    sin_validar.push(nombre);
                }
            }
        }
        assert!(
            sin_validar.is_empty(),
            "comandos sin sesión ni permiso: {sin_validar:?}"
        );
    }

    // B35: ningún comando bloquea state.store antes de llamar a current_actor/require_session
    #[test]
    fn ningun_comando_bloquea_store_antes_de_current_actor() {
        let fuentes = [
            ("auth.rs", include_str!("auth.rs")),
            ("biometric.rs", include_str!("biometric.rs")),
            ("cash.rs", include_str!("cash.rs")),
            ("catalog.rs", include_str!("catalog.rs")),
            ("customers.rs", include_str!("customers.rs")),
            ("pairing.rs", include_str!("pairing.rs")),
            ("printing.rs", include_str!("printing.rs")),
            ("sales.rs", include_str!("sales.rs")),
            ("sync.rs", include_str!("sync.rs")),
            ("system.rs", include_str!("system.rs")),
        ];
        let mut violaciones = Vec::new();
        for (archivo, fuente) in fuentes {
            for bloque in fuente.split("#[tauri::command]").skip(1) {
                let nombre = bloque
                    .split("fn ")
                    .nth(1)
                    .and_then(|r| r.split('(').next())
                    .unwrap_or("?")
                    .trim();
                let pos_store = bloque
                    .find("state.store.lock()")
                    .or_else(|| bloque.find("lock(&state.store)"));
                let pos_actor = [
                    "current_actor(",
                    "require_session(",
                    "require_permission(",
                    "authorize(",
                ]
                .iter()
                .filter_map(|m| bloque.find(m))
                .min();
                if let (Some(ps), Some(pa)) = (pos_store, pos_actor) {
                    if ps < pa {
                        violaciones.push(format!("{archivo}::{nombre}"));
                    }
                }
            }
        }
        assert!(
            violaciones.is_empty(),
            "comandos con riesgo de deadlock (store antes de current_actor): {violaciones:?}"
        );
    }
}
