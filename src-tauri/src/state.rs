use std::path::{Path, PathBuf};

use netscope_application::{AppError, AppResult, network::NetworkService, settings::SettingsService};
use netscope_domain::network::NetworkSnapshot;
use netscope_infrastructure::{
    database::{Database, SqliteInterfaceRepository, SqliteSettingsRepository},
    logging::{self, LogGuard},
};
use netscope_platform::SystemNetworkProbe;

pub struct AppState {
    /// Kept as a `Result` so the window still opens and can explain a database problem.
    services: Result<Services, AppError>,
    pub data_dir: PathBuf,
    pub log_dir: PathBuf,
    _log_guard: Option<LogGuard>,
}

pub struct Services {
    pub settings: SettingsService<SqliteSettingsRepository>,
    network: NetworkService<SystemNetworkProbe, SqliteInterfaceRepository>,
}

impl Services {
    pub async fn network_snapshot(&self) -> AppResult<NetworkSnapshot> {
        let settings = self.settings.get().await?;
        self.network.snapshot(settings.selected_interface.as_deref()).await
    }
}

impl AppState {
    pub async fn initialize(data_dir: &Path, log_dir: &Path) -> Self {
        let log_guard =
            logging::init(log_dir).inspect_err(|error| eprintln!("file logging is disabled: {error}")).ok();
        let services = Database::open(&data_dir.join("netscope.db"))
            .await
            .map(|database| Services {
                settings: SettingsService::new(SqliteSettingsRepository::new(database.clone())),
                network: NetworkService::new(
                    SystemNetworkProbe::default(),
                    SqliteInterfaceRepository::new(database),
                ),
            })
            .inspect_err(|error| tracing::error!(%error, "database unavailable"));
        tracing::info!(version = env!("CARGO_PKG_VERSION"), "NetScope started");
        Self { services, data_dir: data_dir.to_owned(), log_dir: log_dir.to_owned(), _log_guard: log_guard }
    }

    pub fn services(&self) -> AppResult<&Services> {
        self.services.as_ref().map_err(Clone::clone)
    }
}
