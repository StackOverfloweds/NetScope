use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use netscope_application::{
    AppError, AppResult, ErrorCode,
    network::NetworkService,
    ports::ScanRepository,
    scanning::{ScanRequest, ScanService, ScanState},
    settings::SettingsService,
    topology::{SourceReport, TopologyService},
};
use netscope_domain::network::{NetworkInterface, NetworkSnapshot};
use netscope_infrastructure::{
    credentials::OsCredentialStore,
    database::{
        Database, SqliteDeviceRepository, SqliteInterfaceRepository, SqliteScanRepository,
        SqliteSettingsRepository, SqliteTopologyRepository,
    },
    inspect::NetworkInspector,
    logging::{self, LogGuard},
    snmp::NetworkSnmpReader,
};
use netscope_platform::{SystemHostProbe, SystemNetworkProbe, SystemPathProbe};

pub struct AppState {
    /// Kept as a `Result` so the window still opens and can explain a database problem.
    services: Result<Services, AppError>,
    pub data_dir: PathBuf,
    pub log_dir: PathBuf,
    _log_guard: Option<LogGuard>,
}

pub type Scans = ScanService<SystemHostProbe, NetworkInspector, SqliteScanRepository>;

pub type Topology = TopologyService<
    SystemHostProbe,
    SystemPathProbe,
    NetworkSnmpReader,
    OsCredentialStore,
    SqliteTopologyRepository,
    SqliteDeviceRepository,
>;

pub struct Services {
    pub settings: SettingsService<SqliteSettingsRepository>,
    network: NetworkService<SystemNetworkProbe, SqliteInterfaceRepository>,
    pub scans: Arc<Scans>,
    pub devices: SqliteDeviceRepository,
    pub topology: Topology,
}

impl Services {
    pub async fn network_snapshot(&self) -> AppResult<NetworkSnapshot> {
        let settings = self.settings.get().await?;
        self.network.snapshot(settings.selected_interface.as_deref()).await
    }

    async fn interface_in_use(&self) -> AppResult<NetworkInterface> {
        let NetworkSnapshot { interfaces, selection, .. } = self.network_snapshot().await?;
        selection
            .and_then(|selection| interfaces.into_iter().find(|item| item.id == selection.interface_id))
            .ok_or_else(|| {
                AppError::new(ErrorCode::ScanRejected, "This computer is not connected to a network")
                    .with_remediation("Connect to a network, or choose an interface.")
            })
    }

    pub async fn start_scan(&self, request: ScanRequest) -> AppResult<ScanState> {
        self.scans.start(self.interface_in_use().await?, request).await
    }

    pub async fn update_topology(&self, network_id: i64, trace: bool) -> AppResult<Vec<SourceReport>> {
        self.topology.collect(network_id, &self.interface_in_use().await?, trace).await
    }
}

impl AppState {
    pub async fn initialize(
        data_dir: &Path,
        log_dir: &Path,
        on_scan: impl Fn(&ScanState) + Send + Sync + 'static,
    ) -> Self {
        let log_guard =
            logging::init(log_dir).inspect_err(|error| eprintln!("file logging is disabled: {error}")).ok();
        let services = Database::open(&data_dir.join("netscope.db"))
            .await
            .map(|database| Services {
                settings: SettingsService::new(SqliteSettingsRepository::new(database.clone())),
                network: NetworkService::new(
                    SystemNetworkProbe::default(),
                    SqliteInterfaceRepository::new(database.clone()),
                ),
                scans: Arc::new(ScanService::new(
                    SystemHostProbe,
                    NetworkInspector::new(netscope_platform::hostname()),
                    SqliteScanRepository::new(database.clone()),
                    on_scan,
                )),
                topology: TopologyService::new(
                    SystemHostProbe,
                    SystemPathProbe::default(),
                    NetworkSnmpReader,
                    OsCredentialStore::default(),
                    SqliteTopologyRepository::new(database.clone()),
                    SqliteDeviceRepository::new(database.clone()),
                ),
                devices: SqliteDeviceRepository::new(database),
            })
            .inspect_err(|error| tracing::error!(%error, "database unavailable"));
        if let Ok(services) = &services
            && let Err(error) = services.scans.repository().recover().await
        {
            tracing::error!(%error, "unfinished scans could not be marked");
        }
        tracing::info!(version = env!("CARGO_PKG_VERSION"), "NetScope started");
        Self { services, data_dir: data_dir.to_owned(), log_dir: log_dir.to_owned(), _log_guard: log_guard }
    }

    pub fn services(&self) -> AppResult<&Services> {
        self.services.as_ref().map_err(Clone::clone)
    }
}
