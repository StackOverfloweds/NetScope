//! Thin IPC commands: no business logic here.

use netscope_application::{
    AppError, AppResult, ErrorCode,
    ports::{DeviceRepository, ScanDetail, ScanRepository},
    scanning::{ScanRequest, ScanState},
};
use netscope_domain::{
    device::{Device, DeviceCategory, DeviceDetail, KnownNetwork},
    host::HostInfo,
    network::NetworkSnapshot,
    scan::{ScanProfile, ScanSession},
    settings::AppSettings,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, State};
use tauri_specta::Event;

use crate::{events::SettingsChanged, state::AppState};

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
    let saved = state.services()?.settings.update(settings).await?;
    SettingsChanged(saved.clone())
        .emit(&app)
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
