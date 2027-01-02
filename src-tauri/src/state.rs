use std::{
    net::Ipv4Addr,
    path::{Path, PathBuf},
    sync::Arc,
};

use netscope_application::{
    AppError, AppResult, ErrorCode,
    activity::{ActivityRequest, ActivityService, ActivityState},
    diagnostics::{DiagnosticRun, DiagnosticService, Surroundings},
    monitoring::{MonitorService, MonitorState},
    network::NetworkService,
    ports::{DeviceRepository, MonitorRepository, ScanRepository},
    scanning::{ScanRequest, ScanService, ScanState},
    settings::SettingsService,
    topology::{SourceReport, TopologyService},
};
use netscope_domain::{
    activity::ActivitySource,
    device::DeviceStatus,
    diagnostics::DiagnosticRequest,
    network::{NetworkInterface, NetworkSnapshot},
};
use netscope_infrastructure::{
    activity::SystemLookupSource,
    credentials::OsCredentialStore,
    database::{
        Database, SqliteActivityRepository, SqliteDeviceRepository, SqliteDiagnosticRepository,
        SqliteInterfaceRepository, SqliteMonitorRepository, SqliteScanRepository, SqliteSettingsRepository,
        SqliteTopologyRepository,
    },
    inspect::NetworkInspector,
    logging::{self, LogGuard},
    snmp::NetworkSnmpReader,
    tester::SystemNetworkTester,
};
use netscope_platform::{
    Iperf3, SystemCapture, SystemDnsPort, SystemHostProbe, SystemNetworkProbe, SystemPathProbe,
    SystemTrafficMeter,
};

use crate::monitor::AppContext;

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

pub type Diagnostics = DiagnosticService<
    SystemHostProbe,
    SystemPathProbe,
    SystemNetworkTester,
    Iperf3,
    SqliteDiagnosticRepository,
>;

pub type Monitor = MonitorService<
    AppContext,
    SystemHostProbe,
    SystemNetworkTester,
    SystemTrafficMeter,
    SqliteMonitorRepository,
>;

pub type Activity = ActivityService<
    AppContext,
    SystemHostProbe,
    SystemLookupSource<SystemCapture, SystemDnsPort>,
    OsCredentialStore,
    SystemTrafficMeter,
    SqliteActivityRepository,
>;

/// What the app reports to the UI while it works.
pub struct Listeners<S, D, M, A> {
    pub scan: S,
    pub diagnostic: D,
    pub monitor: M,
    pub activity: A,
}

pub struct Services {
    pub settings: Arc<SettingsService<SqliteSettingsRepository>>,
    network: Arc<NetworkService<SystemNetworkProbe, SqliteInterfaceRepository>>,
    pub scans: Arc<Scans>,
    pub devices: SqliteDeviceRepository,
    pub topology: Topology,
    pub diagnostics: Arc<Diagnostics>,
    pub monitor: Arc<Monitor>,
    pub activity: Arc<Activity>,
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

    pub async fn start_diagnostic(&self, request: DiagnosticRequest) -> AppResult<DiagnosticRun> {
        let NetworkSnapshot { interfaces, selection, .. } = self.network_snapshot().await?;
        let interface = selection
            .and_then(|selection| interfaces.into_iter().find(|item| item.id == selection.interface_id));
        let local_devices = match &interface {
            Some(interface) => self.known_devices(interface).await?,
            None => vec![],
        };
        self.diagnostics.start(Surroundings { interface, local_devices }, request)
    }

    /// Finds the routers first, so that the user does not have to know them.
    pub async fn start_activity(&self, request: ActivityRequest) -> AppResult<ActivityState> {
        let needs_routers = request.is_allowed
            && request.settings.source == ActivitySource::Gateway
            && !self.activity.state().is_running;
        let routers = if needs_routers {
            let interface = self.interface_in_use().await?;
            let network_id = self.known_network(&interface).await?;
            self.topology.find_routers(&interface, network_id).await
        } else {
            vec![]
        };
        self.activity.start(request, routers).await
    }

    async fn known_network(&self, interface: &NetworkInterface) -> AppResult<Option<i64>> {
        let networks = self.devices.networks().await?;
        let current = networks.iter().find(|network| {
            let has_range = interface.ipv4.iter().any(|address| address.network == network.cidr);
            has_range
                && network
                    .gateway_ip
                    .as_ref()
                    .is_none_or(|ip| interface.gateways.iter().any(|gateway| gateway.to_string() == *ip))
        });
        Ok(current.map(|network| network.id))
    }

    /// Devices of the network of this interface that were online at the last scan.
    async fn known_devices(&self, interface: &NetworkInterface) -> AppResult<Vec<Ipv4Addr>> {
        let Some(network_id) = self.known_network(interface).await? else { return Ok(vec![]) };
        let devices = self.devices.devices(network_id).await?;
        Ok(devices
            .iter()
            .filter(|device| device.status == DeviceStatus::Online && !device.is_this_computer)
            .filter_map(|device| device.ips.first().copied())
            .collect())
    }

    /// Cleans up after the last time the app closed.
    async fn recover(&self) {
        if let Err(error) = self.scans.repository().recover().await {
            tracing::error!(%error, "unfinished scans could not be marked");
        }
        if let Err(error) = self.monitor.repository().recover().await {
            tracing::error!(%error, "unfinished monitoring could not be marked");
        }
        if let Ok(settings) = self.settings.get().await {
            // Also while nothing is collected, so that nothing stays longer than promised.
            if let Err(error) = self.activity.keep(settings.activity.keep_days).await {
                tracing::error!(%error, "old activity could not be deleted");
            }
            if settings.monitoring.starts_automatically {
                self.monitor.start();
            }
        }
    }

    pub async fn update_topology(&self, network_id: i64, trace: bool) -> AppResult<Vec<SourceReport>> {
        self.topology.collect(network_id, &self.interface_in_use().await?, trace).await
    }
}

impl AppState {
    pub async fn initialize(
        data_dir: &Path,
        log_dir: &Path,
        listeners: Listeners<
            impl Fn(&ScanState) + Send + Sync + 'static,
            impl Fn(&DiagnosticRun) + Send + Sync + 'static,
            impl Fn(&MonitorState) + Send + Sync + 'static,
            impl Fn(&ActivityState) + Send + Sync + 'static,
        >,
    ) -> Self {
        let log_guard =
            logging::init(log_dir).inspect_err(|error| eprintln!("file logging is disabled: {error}")).ok();
        let services = Database::open(&data_dir.join("netscope.db"))
            .await
            .map(|database| {
                let settings =
                    Arc::new(SettingsService::new(SqliteSettingsRepository::new(database.clone())));
                let network = Arc::new(NetworkService::new(
                    SystemNetworkProbe::default(),
                    SqliteInterfaceRepository::new(database.clone()),
                ));
                Services {
                    activity: Arc::new(ActivityService::new(
                        AppContext { settings: Arc::clone(&settings), network: Arc::clone(&network) },
                        SystemHostProbe,
                        SystemLookupSource {
                            capture: Arc::new(SystemCapture),
                            dns_port: Arc::new(SystemDnsPort),
                        },
                        OsCredentialStore::default(),
                        SystemTrafficMeter,
                        SqliteActivityRepository::new(database.clone()),
                        listeners.activity,
                    )),
                    monitor: Arc::new(MonitorService::new(
                        AppContext { settings: Arc::clone(&settings), network: Arc::clone(&network) },
                        SystemHostProbe,
                        SystemNetworkTester,
                        SystemTrafficMeter,
                        SqliteMonitorRepository::new(database.clone()),
                        listeners.monitor,
                    )),
                    settings,
                    network,
                    scans: Arc::new(ScanService::new(
                        SystemHostProbe,
                        NetworkInspector::new(netscope_platform::hostname()),
                        SqliteScanRepository::new(database.clone()),
                        listeners.scan,
                    )),
                    topology: TopologyService::new(
                        SystemHostProbe,
                        SystemPathProbe::new(),
                        NetworkSnmpReader,
                        OsCredentialStore::default(),
                        SqliteTopologyRepository::new(database.clone()),
                        SqliteDeviceRepository::new(database.clone()),
                    ),
                    diagnostics: Arc::new(DiagnosticService::new(
                        SystemHostProbe,
                        SystemPathProbe::new(),
                        SystemNetworkTester,
                        Iperf3,
                        SqliteDiagnosticRepository::new(database.clone()),
                        listeners.diagnostic,
                    )),
                    devices: SqliteDeviceRepository::new(database),
                }
            })
            .inspect_err(|error| tracing::error!(%error, "database unavailable"));
        if let Ok(services) = &services {
            services.recover().await;
        }
        tracing::info!(version = env!("CARGO_PKG_VERSION"), "NetScope started");
        Self { services, data_dir: data_dir.to_owned(), log_dir: log_dir.to_owned(), _log_guard: log_guard }
    }

    pub fn services(&self) -> AppResult<&Services> {
        self.services.as_ref().map_err(Clone::clone)
    }
}
