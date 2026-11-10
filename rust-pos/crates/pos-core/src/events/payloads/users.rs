//! Usuarios, sesión y dispositivos (P).

use serde::{Deserialize, Serialize};

// ==========================================
// 1. Usuarios y Sesión (P)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserCreatedPayload {
    pub user_id: String,
    pub name: String,
    pub username: String,
    pub role: String,
    pub pin_hash: String,
    pub active: bool,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserUpdatedPayload {
    pub user_id: String,
    pub name: Option<String>,
    pub username: Option<String>,
    pub role: Option<String>,
    pub active: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserPinChangedPayload {
    pub user_id: String,
    pub pin_hash: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserDeactivatedPayload {
    pub user_id: String,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthSessionStartedPayload {
    pub session_id: String,
    pub user_id: String,
    pub device_id: String,
    pub started_at: i64,
    /// Cómo entró: `pin` o `sensor` (R59, R64).
    pub method: String,
}

// ==========================================
// 2. Dispositivos (P)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceRevokedPayload {
    pub device_id: String,
    pub revoked_by: String,
    pub reason: String,
    pub revoked_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceQuarantineResolvedPayload {
    pub quarantine_id: String,
    pub action: String,
    pub resolution_note: Option<String>,
}
