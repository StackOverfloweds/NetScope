use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{activity::ActivitySettings, monitoring::MonitoringSettings};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

/// User preferences. Missing fields take their default, so older databases keep loading.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub theme: Theme,
    /// Id of the interface the user chose; `None` lets NetScope choose.
    pub selected_interface: Option<String>,
    /// Links on the map that were not verified for this long become less certain.
    pub topology_stale_hours: u32,
    /// Look for routers on the way to the Internet when the map is updated.
    pub trace_to_internet: bool,
    pub monitoring: MonitoringSettings,
    pub activity: ActivitySettings,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            selected_interface: None,
            topology_stale_hours: 72,
            trace_to_internet: true,
            monitoring: MonitoringSettings::default(),
            activity: ActivitySettings::default(),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn settings_from_an_older_version_still_load() {
        let settings: AppSettings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(settings, AppSettings { theme: Theme::Dark, ..AppSettings::default() });
    }
}
