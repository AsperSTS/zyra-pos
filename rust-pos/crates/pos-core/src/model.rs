use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Un hecho inmutable. La unidad de sincronización.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Event {
    pub id: String,
    pub device_id: String,
    #[serde(default)]
    pub store_id: String,
    pub seq: i64,
    pub hlc: String,
    pub kind: String,
    pub schema_ver: i32,
    #[serde(default)]
    pub actor_id: String,
    pub payload: serde_json::Value,
    pub prev_hash: String,
    pub hash: String,
    pub created_at: i64,
}

/// Cabeza del log de un dispositivo: hasta dónde tiene y con qué hash.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export)]
pub struct Head {
    pub device_id: String,
    pub seq: i64,
    pub hash: String,
}
