//! Usuarios, sesión y alta inicial del negocio.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AuthUser {
    pub id: String,
    pub name: String,
    pub username: String,
    pub role: String,
    /// Permisos del rol (`Permission::as_str`). La UI solo los usa para mostrar u ocultar pantallas;
    /// el backend vuelve a validar cada acción.
    pub permissions: Vec<String>,
}

impl AuthUser {
    /// Arma el usuario con los permisos que corresponden a su rol.
    pub fn new(id: String, name: String, username: String, role: String) -> Self {
        // Un rol desconocido se trata como cajero: el de menos permisos.
        let parsed = role
            .parse::<crate::auth::Role>()
            .unwrap_or(crate::auth::Role::Cashier);
        let permissions = crate::auth::permissions(parsed)
            .iter()
            .map(|p| p.as_str().to_string())
            .collect();
        Self {
            id,
            name,
            username,
            role,
            permissions,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct SetupBusinessInput {
    pub business_name: String,
    pub owner_name: String,
    pub owner_username: Option<String>,
    pub pin: String,
    pub require_open_register: Option<bool>,
    pub seed_demo_data: Option<bool>,
}
