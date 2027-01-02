use netscope_application::{
    activity::ActivityState, diagnostics::DiagnosticRun, monitoring::MonitorState, scanning::ScanState,
};
use netscope_domain::{network::NetworkSnapshot, settings::AppSettings};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct SettingsChanged(pub AppSettings);

/// Sent whenever interfaces, routes or the selection differ from the previous reading.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct NetworkChanged(pub NetworkSnapshot);

/// Carries the complete state, so a missed event does no harm.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct ScanChanged(pub ScanState);

/// Carries the complete run, so a missed event does no harm.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct DiagnosticChanged(pub DiagnosticRun);

/// Sent after every check.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct MonitorChanged(pub MonitorState);

/// Sent after every save, and when collecting starts, stops or has trouble.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct ActivityChanged(pub ActivityState);
