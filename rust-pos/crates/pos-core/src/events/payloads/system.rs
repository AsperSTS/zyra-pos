//! Configuración, reversiones y licencia.

use serde::{Deserialize, Serialize};

// ==========================================
// 9. Configuración (P)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsUpdatedPayload {
    pub key: String,
    pub value: serde_json::Value,
}

// ==========================================
// 10. Reversiones (D)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevertAppliedPayload {
    pub revert_id: String,
    pub target_event_id: String,
    pub compensation_event_ids: Vec<String>,
    /// Eventos que esta reversión deshace (R63). Campo agregado en T7.6.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reverted_event_ids: Vec<String>,
    pub reason: String,
}

// ==========================================
// 13. Licencia (D)
// ==========================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenseInstalledPayload {
    pub license_key: String,
    pub plan: String,
    pub valid_until: i64,
    pub signature: String,
}
