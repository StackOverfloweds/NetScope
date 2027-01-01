//! Thin IPC commands: no business logic here.

use netscope_application::{AppError, AppResult, ErrorCode};
use netscope_domain::{host::HostInfo, network::NetworkSnapshot, settings::AppSettings};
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
