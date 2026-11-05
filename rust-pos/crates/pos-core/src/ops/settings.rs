//! Operaciones de ajustes y configuración del negocio (T2.11, R28, R54).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::auth::{self, Actor, Permission};
use crate::error::{CoreError, Result};
use crate::events::NewEvent;
use crate::ops::users::setup_initial_owner;
use crate::store::Store;
use crate::text;

pub const KEY_BUSINESS_NAME: &str = "business_name";
pub const KEY_RECEIPT_FOOTER: &str = "receipt_footer";
pub const KEY_CURRENCY_SYMBOL: &str = "currency_symbol";
pub const KEY_REQUIRE_OPEN_REGISTER: &str = "require_open_register";
pub const KEY_BLIND_CASH_COUNT: &str = "blind_cash_count";
pub const KEY_SEED_DEMO_DATA: &str = "seed_demo_data";
pub const KEY_LOW_STOCK_DEFAULT: &str = "low_stock_default";
pub const KEY_SESSION_TIMEOUT_MINUTES: &str = "session_timeout_minutes";

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InitialSetupInput {
    pub business_name: String,
    pub owner_name: String,
    pub owner_username: Option<String>,
    pub pin: String,
    pub require_open_register: Option<bool>,
    pub seed_demo_data: Option<bool>,
}

/// Primer arranque: crea al dueño y guarda los ajustes iniciales del negocio (R47, R54).
pub fn setup_business(store: &mut Store, input: InitialSetupInput) -> Result<Actor> {
    let clean_biz = text::clean(&input.business_name);
    if clean_biz.is_empty() {
        return Err(CoreError::msg("Escriba el nombre de su negocio."));
    }

    // Crea el dueño inicial (falla si ya existe uno)
    let actor = setup_initial_owner(
        store,
        &input.owner_name,
        input.owner_username.as_deref(),
        &input.pin,
    )?;

    // Guarda los ajustes iniciales
    let mut batch = vec![NewEvent {
        kind: "settings.updated".into(),
        payload: json!({
            "key": KEY_BUSINESS_NAME,
            "value": clean_biz,
        }),
    }];

    if let Some(req_open) = input.require_open_register {
        batch.push(NewEvent {
            kind: "settings.updated".into(),
            payload: json!({
                "key": KEY_REQUIRE_OPEN_REGISTER,
                "value": if req_open { "true" } else { "false" },
            }),
        });
    }

    if let Some(demo) = input.seed_demo_data {
        batch.push(NewEvent {
            kind: "settings.updated".into(),
            payload: json!({
                "key": KEY_SEED_DEMO_DATA,
                "value": if demo { "true" } else { "false" },
            }),
        });
    }

    store.emit_batch(Some(&actor.user_id), batch)?;
    Ok(actor)
}

/// Actualiza un ajuste individual de configuración (R28, R54).
pub fn update_setting(actor: &Actor, store: &mut Store, key: &str, value: &str) -> Result<Value> {
    auth::require(actor, Permission::Configuracion)?;

    let clean_key = key.trim();
    if clean_key.is_empty() {
        return Err(CoreError::msg("La clave de configuración es obligatoria."));
    }

    let event = NewEvent {
        kind: "settings.updated".into(),
        payload: json!({
            "key": clean_key,
            "value": value.trim(),
        }),
    };

    store.emit_batch(Some(&actor.user_id), vec![event])?;
    Ok(json!({
        "key": clean_key,
        "value": value.trim(),
    }))
}

/// Actualiza múltiples ajustes en un solo lote atómico.
pub fn update_settings(
    actor: &Actor,
    store: &mut Store,
    updates: HashMap<String, String>,
) -> Result<Value> {
    auth::require(actor, Permission::Configuracion)?;

    if updates.is_empty() {
        return Ok(json!({"updated": 0}));
    }

    let mut batch = Vec::with_capacity(updates.len());
    for (k, v) in updates {
        let clean_k = k.trim().to_string();
        if clean_k.is_empty() {
            continue;
        }
        batch.push(NewEvent {
            kind: "settings.updated".into(),
            payload: json!({
                "key": clean_k,
                "value": v.trim(),
            }),
        });
    }

    let count = batch.len();
    store.emit_batch(Some(&actor.user_id), batch)?;
    Ok(json!({"updated": count}))
}
