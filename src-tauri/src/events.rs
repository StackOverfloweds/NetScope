use netscope_domain::{network::NetworkSnapshot, settings::AppSettings};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct SettingsChanged(pub AppSettings);

/// Sent whenever interfaces, routes or the selection differ from the previous reading.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct NetworkChanged(pub NetworkSnapshot);
