use std::{future::Future, net::Ipv4Addr, time::Duration};

use netscope_domain::{
    device::{Device, DeviceCategory, DeviceDetail, DeviceService, HostObservation, KnownNetwork, OpenPort},
    network::{NetworkInterface, NetworkState, ProbeWarning},
    scan::{ScanConfig, ScanProfile, ScanSession, ScanStatus},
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

/// Where a scan runs from.
#[derive(Debug, Clone)]
pub struct ScanScope {
    pub interface: NetworkInterface,
    pub source: Ipv4Addr,
    /// The target is reachable without a router, so ARP works.
    pub is_on_link: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NeighborState {
    /// The device answered during this scan.
    Confirmed,
    /// The OS is still waiting for an answer.
    Pending,
    /// Known from before this scan. The OS checks it again only after the entry gets old, so the
    /// device may already be gone.
    Remembered,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Neighbor {
    pub ip: Ipv4Addr,
    pub mac: Option<String>,
    pub state: NeighborState,
}

pub trait HostProbe: Send + Sync + 'static {
    type Session: ProbeSession;
    fn open(&self, scope: &ScanScope) -> impl Future<Output = (Self::Session, Vec<ProbeWarning>)> + Send;
}

/// Finds out whether hosts are present, using normal user rights.
pub trait ProbeSession: Send + Sync {
    /// Round-trip time, or `None` without an answer.
    fn ping(&self, ip: Ipv4Addr, timeout: Duration) -> impl Future<Output = Option<Duration>> + Send;
    /// Makes the OS send an ARP request. Returns the MAC if the OS reports it right away; otherwise
    /// it appears in `neighbors`.
    fn solicit(&self, ip: Ipv4Addr) -> impl Future<Output = Option<String>> + Send;
    fn neighbors(&self) -> impl Future<Output = Vec<Neighbor>> + Send;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announcement {
    pub ip: Ipv4Addr,
    pub hostname: Option<String>,
    pub service: DeviceService,
}

/// Asks hosts that are already known to be present for more details.
pub trait HostInspector: Send + Sync + 'static {
    fn own_hostname(&self) -> Option<String>;
    fn vendor(&self, mac: &str) -> Option<String>;
    fn mdns(&self, scope: &ScanScope, listen: Duration) -> impl Future<Output = Vec<Announcement>> + Send;
    fn ssdp(&self, scope: &ScanScope, listen: Duration) -> impl Future<Output = Vec<Announcement>> + Send;
    fn dns_name(&self, scope: &ScanScope, ip: Ipv4Addr) -> impl Future<Output = Option<String>> + Send;
    fn netbios_name(&self, scope: &ScanScope, ip: Ipv4Addr) -> impl Future<Output = Option<String>> + Send;
    /// `None` unless the port accepts a connection.
    fn open_port(
        &self,
        scope: &ScanScope,
        ip: Ipv4Addr,
        port: u16,
        timeout: Duration,
    ) -> impl Future<Output = Option<OpenPort>> + Send;
}

#[derive(Debug, Clone)]
pub struct NewScan {
    pub interface_id: String,
    pub network_cidr: String,
    pub network_label: Option<String>,
    pub gateway_ip: Option<Ipv4Addr>,
    pub gateway_mac: Option<String>,
    pub target: String,
    pub config: ScanConfig,
    pub hosts_total: u32,
}

#[derive(Debug, Clone)]
pub struct ScanOutcome {
    pub status: ScanStatus,
    pub hosts_probed: u32,
    pub hosts: Vec<HostObservation>,
    /// Addresses that were fully probed. Known devices there that did not answer are offline.
    pub covered: Vec<Ipv4Addr>,
    pub error: Option<String>,
}

pub trait ScanRepository: Send + Sync + 'static {
    /// Marks scans that were cut off when the app last closed.
    fn recover(&self) -> impl Future<Output = AppResult<()>> + Send;
    fn begin(&self, scan: NewScan) -> impl Future<Output = AppResult<ScanSession>> + Send;
    fn finish(
        &self,
        scan_id: i64,
        outcome: ScanOutcome,
    ) -> impl Future<Output = AppResult<ScanSession>> + Send;
    /// Newest first.
    fn scans(&self) -> impl Future<Output = AppResult<Vec<ScanSession>>> + Send;
    fn scan_detail(&self, scan_id: i64) -> impl Future<Output = AppResult<ScanDetail>> + Send;
    fn profiles(&self) -> impl Future<Output = AppResult<Vec<ScanProfile>>> + Send;
    fn save_custom_profile(&self, config: &ScanConfig) -> impl Future<Output = AppResult<()>> + Send;
}

pub trait DeviceRepository: Send + Sync {
    /// Most recently scanned first.
    fn networks(&self) -> impl Future<Output = AppResult<Vec<KnownNetwork>>> + Send;
    fn devices(&self, network_id: i64) -> impl Future<Output = AppResult<Vec<Device>>> + Send;
    fn device(&self, id: i64) -> impl Future<Output = AppResult<DeviceDetail>> + Send;
    fn correct(
        &self,
        id: i64,
        custom_name: Option<String>,
        category: Option<DeviceCategory>,
    ) -> impl Future<Output = AppResult<()>> + Send;
}

/// A finished scan, compared with the previous completed scan of the same range.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ScanDetail {
    pub scan: ScanSession,
    pub devices: Vec<Device>,
    pub compared_with: Option<i64>,
    pub appeared: Vec<i64>,
    pub disappeared: Vec<Device>,
}
