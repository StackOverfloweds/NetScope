use serde::{Deserialize, Serialize};
use specta::Type;

/// The computer NetScope runs on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HostInfo {
    pub os_family: String,
    /// Full product name, when the OS exposes it.
    pub os_name: Option<String>,
    pub arch: String,
}
