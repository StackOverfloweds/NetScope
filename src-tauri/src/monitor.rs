use std::sync::Arc;

use netscope_application::{
    AppResult, network::NetworkService, ports::MonitorContext, settings::SettingsService,
};
use netscope_domain::{
    monitoring::MonitoringSettings,
    network::{NetworkInterface, NetworkSnapshot},
};
use netscope_infrastructure::database::{SqliteInterfaceRepository, SqliteSettingsRepository};
use netscope_platform::SystemNetworkProbe;

/// The settings and the network that the rest of the app uses too.
pub struct AppContext {
    pub settings: Arc<SettingsService<SqliteSettingsRepository>>,
    pub network: Arc<NetworkService<SystemNetworkProbe, SqliteInterfaceRepository>>,
}

impl MonitorContext for AppContext {
    async fn settings(&self) -> AppResult<MonitoringSettings> {
        Ok(self.settings.get().await?.monitoring)
    }

    async fn interface(&self) -> AppResult<Option<NetworkInterface>> {
        let settings = self.settings.get().await?;
        let NetworkSnapshot { interfaces, selection, .. } =
            self.network.snapshot(settings.selected_interface.as_deref()).await?;
        Ok(selection
            .and_then(|selection| interfaces.into_iter().find(|item| item.id == selection.interface_id)))
    }
}
