//! Thin IPC commands: no business logic here.

use netscope_application::{
    AppError, AppResult, ErrorCode,
    activity::{ActivityRequest, ActivityState},
    diagnostics::DiagnosticRun,
    monitoring::MonitorState,
    ports::{
        DeviceRepository, DiagnosticRepository, MonitorRepository, ScanDetail, ScanRepository,
        SnmpCredential, SnmpProfile,
    },
    scanning::{ScanRequest, ScanState},
    topology::SourceReport,
};
use netscope_domain::{
    activity::{ActivityFilter, ActivityReport},
    device::{Device, DeviceCategory, DeviceDetail, KnownNetwork},
    diagnostics::DiagnosticRequest,
    host::HostInfo,
    monitoring::{History, HistoryRange, MonitorEvent, TargetKind},
    network::NetworkSnapshot,
    scan::{ScanProfile, ScanSession},
    settings::AppSettings,
    topology::{ConnectionType, Position, TopologyMap},
};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager, State};
use tauri_specta::Event;

use crate::{
    events::SettingsChanged,
    export::{self, ExportFormat},
    state::{AppState, Services},
};

#[derive(Debug, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    host: HostInfo,
    data_dir: String,
    log_dir: String,
}

#[tauri::command]
pub fn get_app_info(state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        host: netscope_platform::host_info(),
        data_dir: state.data_dir.display().to_string(),
        log_dir: state.log_dir.display().to_string(),
    }
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> AppResult<AppSettings> {
    state.services()?.settings.get().await
}

#[tauri::command]
pub async fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> AppResult<AppSettings> {
    let services = state.services()?;
    let saved = save_settings(&app, services, settings).await?;
    services.monitor.reload();
    services.activity.keep(saved.activity.keep_days).await?;
    Ok(saved)
}

async fn save_settings(
    app: &AppHandle,
    services: &Services,
    settings: AppSettings,
) -> AppResult<AppSettings> {
    let saved = services.settings.update(settings).await?;
    SettingsChanged(saved.clone())
        .emit(app)
        .map_err(|error| AppError::new(ErrorCode::Internal, error.to_string()))?;
    Ok(saved)
}

#[tauri::command]
pub async fn get_network(state: State<'_, AppState>) -> AppResult<NetworkSnapshot> {
    state.services()?.network_snapshot().await
}

#[tauri::command]
pub async fn start_scan(state: State<'_, AppState>, request: ScanRequest) -> AppResult<ScanState> {
    state.services()?.start_scan(request).await
}

#[tauri::command]
pub fn cancel_scan(state: State<'_, AppState>) -> AppResult<()> {
    state.services()?.scans.cancel();
    Ok(())
}

#[tauri::command]
pub fn get_scan_state(state: State<'_, AppState>) -> AppResult<Option<ScanState>> {
    Ok(state.services()?.scans.state())
}

#[tauri::command]
pub async fn get_scan_profiles(state: State<'_, AppState>) -> AppResult<Vec<ScanProfile>> {
    state.services()?.scans.repository().profiles().await
}

#[tauri::command]
pub async fn get_scans(state: State<'_, AppState>) -> AppResult<Vec<ScanSession>> {
    state.services()?.scans.repository().scans().await
}

#[tauri::command]
pub async fn get_scan_detail(state: State<'_, AppState>, scan_id: i64) -> AppResult<ScanDetail> {
    state.services()?.scans.repository().scan_detail(scan_id).await
}

#[tauri::command]
pub async fn get_networks(state: State<'_, AppState>) -> AppResult<Vec<KnownNetwork>> {
    state.services()?.devices.networks().await
}

#[tauri::command]
pub async fn get_devices(state: State<'_, AppState>, network_id: i64) -> AppResult<Vec<Device>> {
    state.services()?.devices.devices(network_id).await
}

#[tauri::command]
pub async fn get_device(state: State<'_, AppState>, device_id: i64) -> AppResult<DeviceDetail> {
    state.services()?.devices.device(device_id).await
}

/// Stores the user's own name and category; `None` returns to what was detected.
#[tauri::command]
pub async fn correct_device(
    state: State<'_, AppState>,
    device_id: i64,
    custom_name: Option<String>,
    category: Option<DeviceCategory>,
) -> AppResult<()> {
    state.services()?.devices.correct(device_id, custom_name, category).await
}

#[tauri::command]
pub async fn get_topology(state: State<'_, AppState>, network_id: i64) -> AppResult<TopologyMap> {
    let services = state.services()?;
    let settings = services.settings.get().await?;
    services.topology.map(network_id, settings.topology_stale_hours).await
}

/// Collects new evidence. `trace` sends a few packets towards the Internet.
#[tauri::command]
pub async fn update_topology(
    state: State<'_, AppState>,
    network_id: i64,
    trace: bool,
) -> AppResult<Vec<SourceReport>> {
    state.services()?.update_topology(network_id, trace).await
}

/// Without a position, the node returns to its automatic place; without a node, all of them do.
#[tauri::command]
pub async fn place_topology_node(
    state: State<'_, AppState>,
    network_id: i64,
    node: Option<String>,
    position: Option<Position>,
) -> AppResult<()> {
    state.services()?.topology.place(network_id, node.as_deref(), position).await
}

/// Without a connection, the link drawn by the user is removed.
#[tauri::command]
pub async fn set_topology_link(
    state: State<'_, AppState>,
    network_id: i64,
    a: i64,
    b: i64,
    connection: Option<ConnectionType>,
) -> AppResult<()> {
    state.services()?.topology.set_link(network_id, a, b, connection).await
}

#[tauri::command]
pub async fn get_snmp_profiles(state: State<'_, AppState>) -> AppResult<Vec<SnmpProfile>> {
    state.services()?.topology.snmp_profiles().await
}

/// Returns `false` when the password is only remembered until NetScope closes.
#[tauri::command]
pub async fn add_snmp_profile(
    state: State<'_, AppState>,
    name: String,
    credential: SnmpCredential,
) -> AppResult<bool> {
    state.services()?.topology.add_snmp_profile(&name, &credential).await
}

#[tauri::command]
pub async fn delete_snmp_profile(state: State<'_, AppState>, profile_id: i64) -> AppResult<()> {
    state.services()?.topology.delete_snmp_profile(profile_id).await
}

#[tauri::command]
pub async fn assign_snmp_profile(
    state: State<'_, AppState>,
    device_id: i64,
    profile_id: Option<i64>,
) -> AppResult<()> {
    state.services()?.topology.assign_snmp_profile(device_id, profile_id).await
}

#[tauri::command]
pub async fn start_diagnostic(
    state: State<'_, AppState>,
    request: DiagnosticRequest,
) -> AppResult<DiagnosticRun> {
    state.services()?.start_diagnostic(request).await
}

#[tauri::command]
pub fn cancel_diagnostic(state: State<'_, AppState>) -> AppResult<()> {
    state.services()?.diagnostics.cancel();
    Ok(())
}

#[tauri::command]
pub fn get_diagnostic_state(state: State<'_, AppState>) -> AppResult<Option<DiagnosticRun>> {
    Ok(state.services()?.diagnostics.state())
}

/// Newest first.
#[tauri::command]
pub async fn get_diagnostic_runs(state: State<'_, AppState>) -> AppResult<Vec<DiagnosticRun>> {
    state.services()?.diagnostics.repository().runs().await
}

/// Name and version of iperf3, if it is installed.
#[tauri::command]
pub async fn get_lan_speed_tool(state: State<'_, AppState>) -> AppResult<Option<String>> {
    Ok(state.services()?.diagnostics.lan_tool().await)
}

/// Starts, or goes on after a pause.
#[tauri::command]
pub async fn start_monitoring(state: State<'_, AppState>) -> AppResult<MonitorState> {
    Ok(state.services()?.monitor.start())
}

#[tauri::command]
pub fn pause_monitoring(state: State<'_, AppState>) -> AppResult<()> {
    state.services()?.monitor.pause();
    Ok(())
}

#[tauri::command]
pub fn stop_monitoring(state: State<'_, AppState>) -> AppResult<()> {
    state.services()?.monitor.stop();
    Ok(())
}

#[tauri::command]
pub fn get_monitor_state(state: State<'_, AppState>) -> AppResult<MonitorState> {
    Ok(state.services()?.monitor.state())
}

#[tauri::command]
pub async fn get_monitor_history(
    state: State<'_, AppState>,
    network_id: i64,
    kind: TargetKind,
    device_id: Option<i64>,
    range: HistoryRange,
) -> AppResult<History> {
    state.services()?.monitor.repository().history(network_id, kind, device_id, range).await
}

/// Outages and recoveries, newest first.
#[tauri::command]
pub async fn get_monitor_events(state: State<'_, AppState>, network_id: i64) -> AppResult<Vec<MonitorEvent>> {
    state.services()?.monitor.repository().events(network_id).await
}

#[tauri::command]
pub async fn get_monitored_devices(state: State<'_, AppState>, network_id: i64) -> AppResult<Vec<i64>> {
    let devices = state.services()?.monitor.repository().monitored(network_id).await?;
    Ok(devices.into_iter().map(|(id, _)| id).collect())
}

#[tauri::command]
pub async fn set_device_monitored(
    state: State<'_, AppState>,
    device_id: i64,
    is_monitored: bool,
) -> AppResult<()> {
    let monitor = &state.services()?.monitor;
    monitor.repository().set_monitored(device_id, is_monitored).await?;
    monitor.reload();
    Ok(())
}

/// Saves an exported map in the Downloads folder and returns its path.
#[tauri::command]
pub async fn save_export(app: AppHandle, format: ExportFormat, content: String) -> AppResult<String> {
    let folder = app.path().download_dir().or_else(|_| app.path().home_dir()).map_err(|error| {
        AppError::new(ErrorCode::ExportFailed, format!("There is no folder to save to: {error}"))
    })?;
    export::save(&folder, format, &content)
}

#[tauri::command]
pub async fn start_activity(
    app: AppHandle,
    state: State<'_, AppState>,
    request: ActivityRequest,
) -> AppResult<ActivityState> {
    let services = state.services()?;
    let activity = request.settings.clone();
    let started = services.start_activity(request).await?;
    // Only what worked is worth remembering.
    let settings = AppSettings { activity, ..services.settings.get().await? };
    save_settings(&app, services, settings).await?;
    Ok(started)
}

#[tauri::command]
pub fn stop_activity(state: State<'_, AppState>) -> AppResult<()> {
    state.services()?.activity.stop();
    Ok(())
}

#[tauri::command]
pub fn get_activity_state(state: State<'_, AppState>) -> AppResult<ActivityState> {
    Ok(state.services()?.activity.state())
}

#[tauri::command]
pub async fn get_activity(
    state: State<'_, AppState>,
    network_id: i64,
    range: HistoryRange,
    filter: ActivityFilter,
) -> AppResult<ActivityReport> {
    state.services()?.activity.report(network_id, range, &filter).await
}

#[tauri::command]
pub async fn delete_activity(state: State<'_, AppState>) -> AppResult<()> {
    state.services()?.activity.delete_all().await
}
