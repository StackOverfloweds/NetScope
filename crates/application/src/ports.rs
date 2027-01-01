use std::future::Future;

use netscope_domain::{
    network::{NetworkInterface, NetworkState},
    settings::AppSettings,
};

use crate::AppResult;

pub trait SettingsRepository: Send + Sync {
    /// Returns `None` when nothing has been saved yet.
    fn load(&self) -> impl Future<Output = AppResult<Option<AppSettings>>> + Send;
    fn save(&self, settings: &AppSettings) -> impl Future<Output = AppResult<()>> + Send;
}

/// Reads the interfaces and routes of this computer.
pub trait NetworkProbe: Send + Sync {
    fn read(&self) -> impl Future<Output = AppResult<NetworkState>> + Send;
}

pub trait InterfaceRepository: Send + Sync {
    fn save(&self, interfaces: &[NetworkInterface]) -> impl Future<Output = AppResult<()>> + Send;
}
