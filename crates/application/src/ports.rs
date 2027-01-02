use std::{
    future::Future,
    net::{IpAddr, Ipv4Addr},
    time::Duration,
};

use netscope_domain::{
    activity::{ActivityCount, Recognized},
    device::{Device, DeviceCategory, DeviceDetail, DeviceService, HostObservation, KnownNetwork, OpenPort},
    diagnostics::{LanDirection, SpeedResult, SpeedSource},
    monitoring::{History, HistoryRange, MonitorEvent, MonitoringSettings, TargetKind},
    network::{NetworkInterface, NetworkState, ProbeWarning},
    scan::{ScanConfig, ScanProfile, ScanSession, ScanStatus},
    settings::AppSettings,
    topology::{ConnectionType, Fact, Observation, Position, RemoteDevice, TopologyMap},
};

use crate::{AppResult, diagnostics::DiagnosticRun};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HopReply {
    pub from: Ipv4Addr,
    /// The target itself answered, not a router on the way.
    pub reached_target: bool,
    pub rtt: Duration,
}

/// What a source could tell, or why it could not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reading<T> {
    Found(T),
    Unavailable { message: String, remediation: Option<String> },
}

/// Reads how this computer itself is connected, using normal user rights.
pub trait PathProbe: Send + Sync + 'static {
    /// Sends one packet that may pass `ttl` routers, and waits for whoever answers.
    fn hop(
        &self,
        source: Ipv4Addr,
        target: Ipv4Addr,
        ttl: u8,
        timeout: Duration,
    ) -> impl Future<Output = Option<HopReply>> + Send;
    /// Round-trip time if the target itself answers a ping that may pass only `ttl` routers, itself
    /// included.
    fn reaches(
        &self,
        source: Ipv4Addr,
        target: Ipv4Addr,
        ttl: u8,
        timeout: Duration,
    ) -> impl Future<Output = Option<Duration>> + Send;
    /// The first router whose next link is as narrow as PPPoE: full packets of 1500 bytes do not
    /// pass, slightly smaller ones do.
    fn pppoe_router(
        &self,
        source: Ipv4Addr,
        target: Ipv4Addr,
        timeout: Duration,
    ) -> impl Future<Output = Option<Ipv4Addr>> + Send;
    fn lldp(&self, interface: &NetworkInterface) -> impl Future<Output = Reading<Vec<RemoteDevice>>> + Send;
}

/// Everything a device told about itself over SNMP.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SnmpReport {
    pub name: Option<String>,
    pub description: Option<String>,
    /// The role the device states for itself, with the reason.
    pub role: Option<(DeviceCategory, String)>,
    pub macs: Vec<String>,
    pub ips: Vec<Ipv4Addr>,
    /// Local port, neighbor, and whether CDP (instead of LLDP) reported it.
    pub neighbors: Vec<(Option<String>, RemoteDevice, bool)>,
    /// Learned addresses per port.
    pub ports: Vec<(String, Vec<String>)>,
}

/// Reads devices. Never writes to them and never guesses credentials.
pub trait SnmpReader: Send + Sync + 'static {
    fn read(
        &self,
        ip: Ipv4Addr,
        credential: &SnmpCredential,
    ) -> impl Future<Output = Reading<SnmpReport>> + Send;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum SnmpAuth {
    Sha1,
    Sha256,
    Sha512,
    Md5,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum SnmpCipher {
    Aes128,
    Aes256,
    Des,
}

/// Secrets. `Debug` does not print them, so they cannot end up in a log by accident.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case", tag = "version")]
pub enum SnmpCredential {
    V1 {
        community: String,
    },
    V2c {
        community: String,
    },
    #[serde(rename_all = "camelCase")]
    V3 {
        username: String,
        auth: Option<SnmpAuth>,
        auth_password: String,
        cipher: Option<SnmpCipher>,
        cipher_password: String,
    },
}

impl SnmpCredential {
    pub fn version(&self) -> &'static str {
        match self {
            Self::V1 { .. } => "v1",
            Self::V2c { .. } => "v2c",
            Self::V3 { .. } => "v3",
        }
    }
}

impl std::fmt::Debug for SnmpCredential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SnmpCredential({}, hidden)", self.version())
    }
}

/// Keeps secrets in the credential storage of the OS.
pub trait CredentialStore: Send + Sync + 'static {
    /// Returns `false` when the OS storage is not available and the secret is only kept in memory.
    fn save(&self, reference: &str, secret: &str) -> impl Future<Output = AppResult<bool>> + Send;
    /// `None` when the secret is gone, for example because it was only kept in memory.
    fn load(&self, reference: &str) -> impl Future<Output = AppResult<Option<String>>> + Send;
    fn delete(&self, reference: &str) -> impl Future<Output = AppResult<()>> + Send;
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SnmpProfile {
    pub id: i64,
    pub name: String,
    pub version: String,
    /// Devices that are asked with this profile.
    pub device_ids: Vec<i64>,
}

pub trait TopologyRepository: Send + Sync + 'static {
    /// Records the use of a credential, never its content.
    fn audit(&self, action: &str, target: &str) -> impl Future<Output = AppResult<()>> + Send;
    fn observations(&self, network_id: i64) -> impl Future<Output = AppResult<Vec<Observation>>> + Send;
    /// Replaces what this source reported earlier.
    fn replace_facts(
        &self,
        network_id: i64,
        source: &str,
        facts: &[Fact],
    ) -> impl Future<Output = AppResult<()>> + Send;
    /// Stores the links, and fills in positions and since when each link is known.
    fn sync(&self, network_id: i64, map: &mut TopologyMap) -> impl Future<Output = AppResult<()>> + Send;
    /// `None` returns to the automatic position; without a node, all of them do.
    fn place(
        &self,
        network_id: i64,
        node: Option<&str>,
        position: Option<Position>,
    ) -> impl Future<Output = AppResult<()>> + Send;
    fn set_link(
        &self,
        network_id: i64,
        a: i64,
        b: i64,
        connection: Option<ConnectionType>,
    ) -> impl Future<Output = AppResult<()>> + Send;
    /// Records the role a device stated for itself.
    fn identify(
        &self,
        device_id: i64,
        category: DeviceCategory,
        reason: &str,
    ) -> impl Future<Output = AppResult<()>> + Send;
    fn snmp_profiles(&self) -> impl Future<Output = AppResult<Vec<SnmpProfile>>> + Send;
    fn add_snmp_profile(
        &self,
        name: &str,
        version: &str,
        reference: &str,
    ) -> impl Future<Output = AppResult<()>> + Send;
    /// Returns the reference of the secret that is no longer needed.
    fn delete_snmp_profile(&self, id: i64) -> impl Future<Output = AppResult<String>> + Send;
    fn assign_snmp_profile(
        &self,
        device_id: i64,
        profile_id: Option<i64>,
    ) -> impl Future<Output = AppResult<()>> + Send;
    /// Devices of this network with the reference of the secret to use.
    fn snmp_targets(&self, network_id: i64) -> impl Future<Output = AppResult<Vec<(i64, String)>>> + Send;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsAnswer {
    /// How long the server took, also when it knows no address. `None` when it stayed silent.
    pub time: Option<Duration>,
    pub addresses: Result<Vec<String>, String>,
}

/// Talks to name servers and speed test servers.
pub trait NetworkTester: Send + Sync + 'static {
    /// Asks the system, as every other app does. The error is readable text.
    fn addresses(&self, name: &str) -> impl Future<Output = Result<Vec<IpAddr>, String>> + Send;
    /// Asks one server directly, without any cache of this computer.
    fn ask_dns(
        &self,
        server: IpAddr,
        name: &str,
        timeout: Duration,
    ) -> impl Future<Output = DnsAnswer> + Send;
    fn hostname(
        &self,
        interface: &NetworkInterface,
        ip: Ipv4Addr,
    ) -> impl Future<Output = Option<String>> + Send;
    fn connects(&self, ip: Ipv4Addr, port: u16, timeout: Duration) -> impl Future<Output = bool> + Send;
    /// Reports the speed while it is measured; the last report is the result.
    fn speed(
        &self,
        source: &SpeedSource,
        report: &(impl Fn(SpeedResult) + Send + Sync),
    ) -> impl Future<Output = AppResult<()>> + Send;
}

/// Measures the speed to another device with iperf3.
pub trait LanSpeedMeter: Send + Sync + 'static {
    /// `None` when the tool is not installed.
    fn version(&self) -> impl Future<Output = Option<String>> + Send;
    fn measure(
        &self,
        ip: Ipv4Addr,
        port: u16,
        seconds: u32,
        is_download: bool,
    ) -> impl Future<Output = AppResult<LanDirection>> + Send;
}

pub trait DiagnosticRepository: Send + Sync + 'static {
    fn save(&self, run: &DiagnosticRun) -> impl Future<Output = AppResult<i64>> + Send;
    /// Newest first.
    fn runs(&self) -> impl Future<Output = AppResult<Vec<DiagnosticRun>>> + Send;
}

/// Tells one network from another with the same address range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkIdentity {
    pub interface_id: String,
    pub cidr: String,
    pub label: Option<String>,
    pub gateway_ip: Option<Ipv4Addr>,
    pub gateway_mac: Option<String>,
}

/// What the user wants to be watched, and where.
pub trait MonitorContext: Send + Sync + 'static {
    fn settings(&self) -> impl Future<Output = AppResult<MonitoringSettings>> + Send;
    /// The interface in use, or `None` when nothing is connected.
    fn interface(&self) -> impl Future<Output = AppResult<Option<NetworkInterface>>> + Send;
}

/// Bytes since the interface started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counters {
    pub received: u64,
    pub sent: u64,
}

pub trait TrafficMeter: Send + Sync + 'static {
    fn counters(&self, interface: &NetworkInterface) -> Option<Counters>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metric {
    Latency,
    Dns,
    Received,
    Sent,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NewSample {
    pub target_id: i64,
    pub metric: Metric,
    /// `None` when there was no answer.
    pub value: Option<f64>,
}

pub trait MonitorRepository: Send + Sync + 'static {
    /// Marks sessions that were cut off when the app last closed.
    fn recover(&self) -> impl Future<Output = AppResult<()>> + Send;
    /// Returns the ids of the session and its network.
    fn begin_session(
        &self,
        network: &NetworkIdentity,
        interval_ms: u32,
    ) -> impl Future<Output = AppResult<(i64, i64)>> + Send;
    fn set_paused(&self, is_paused: bool) -> impl Future<Output = AppResult<()>> + Send;
    fn end_sessions(&self) -> impl Future<Output = AppResult<()>> + Send;
    fn add_target(
        &self,
        session_id: i64,
        kind: TargetKind,
        device_id: Option<i64>,
        address: &str,
    ) -> impl Future<Output = AppResult<i64>> + Send;
    /// Devices the user chose, with their latest address.
    fn monitored(&self, network_id: i64) -> impl Future<Output = AppResult<Vec<(i64, Ipv4Addr)>>> + Send;
    fn set_monitored(&self, device_id: i64, is_monitored: bool)
    -> impl Future<Output = AppResult<()>> + Send;
    fn record(
        &self,
        network_id: i64,
        at: i64,
        samples: &[NewSample],
        events: &[MonitorEvent],
    ) -> impl Future<Output = AppResult<()>> + Send;
    /// Summarizes recent samples, and deletes what is too old.
    fn maintain(
        &self,
        now: i64,
        keep_days: u32,
        is_first: bool,
    ) -> impl Future<Output = AppResult<()>> + Send;
    /// The latest completed speed test since this time, in bits per second.
    fn latest_download(&self, since: i64) -> impl Future<Output = AppResult<Option<u64>>> + Send;
    fn history(
        &self,
        network_id: i64,
        kind: TargetKind,
        device_id: Option<i64>,
        range: HistoryRange,
    ) -> impl Future<Output = AppResult<History>> + Send;
    /// Newest first.
    fn events(&self, network_id: i64) -> impl Future<Output = AppResult<Vec<MonitorEvent>>> + Send;
}

/// One name that a device looked up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lookup {
    pub at: i64,
    pub client: IpAddr,
    pub name: String,
}

/// What a device exchanged with one service since the last report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Traffic {
    pub at: i64,
    pub client: IpAddr,
    pub label: Recognized,
    /// New connections.
    pub connections: u32,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Observed {
    Lookups(Vec<Lookup>),
    /// Comes about every second, also when nothing happened.
    Traffic {
        uses: Vec<Traffic>,
        /// Packets that came too fast to be read.
        missed: u64,
        /// For the source that listens to the routers, nearest first.
        gateways: Vec<GatewayStatus>,
    },
}

/// What a router on the way to the Internet tells at the moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GatewayStatus {
    pub address: Ipv4Addr,
    /// Received and sent by its Internet connection, in bits per second. `None` if it does not tell.
    pub total_bps: Option<(u64, u64)>,
    /// It tells a total, but that does not change with the traffic.
    pub counts_wrong: bool,
    /// Copies of packets arrive, which tell the service and the device.
    pub has_copies: bool,
    /// Summaries of connections arrive, which tell the device.
    pub has_flows: bool,
    /// DNS answers arrive, which tell the service.
    pub has_names: bool,
    /// What is shown comes from this router.
    pub is_in_use: bool,
}

/// A frame of which at least the start is in the buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    pub captured: usize,
    pub length: usize,
}

pub trait FrameReader: Send + 'static {
    /// Waits for a short time. `None` when nothing came.
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<Option<Frame>>;
    /// Frames that were lost since the last time.
    fn missed(&mut self) -> u64;
}

/// Opens a network card to read everything that arrives there.
pub trait FrameCapture: Send + Sync + 'static {
    type Reader: FrameReader;
    /// May wait for the user to permit it.
    fn open(&self, interface: &str) -> AppResult<Self::Reader>;
}

/// Both ways in which devices ask a DNS server.
pub struct DnsSockets {
    pub udp: std::net::UdpSocket,
    pub tcp: std::net::TcpListener,
}

/// Opens the DNS port where normal programs may not.
pub trait DnsPort: Send + Sync + 'static {
    /// May wait for the user to permit it.
    fn open(&self, address: Ipv4Addr) -> AppResult<DnsSockets>;
}

#[derive(Clone, PartialEq, Eq)]
pub enum SourceConfig {
    Capture {
        interface: String,
        networks: Vec<ipnet::IpNet>,
    },
    Gateway {
        /// Of this computer, where the router sends what it sees.
        address: Ipv4Addr,
        /// Nearest first.
        routers: Vec<Ipv4Addr>,
        interface: Box<NetworkInterface>,
        networks: Vec<ipnet::IpNet>,
    },
    OwnServer {
        address: Ipv4Addr,
        port: u16,
        /// Only devices in these networks get an answer.
        networks: Vec<ipnet::IpNet>,
        upstreams: Vec<IpAddr>,
    },
    AdguardHome {
        url: String,
        username: String,
        password: String,
    },
    PiHole {
        url: String,
        password: String,
    },
}

/// Learns what devices use.
pub trait LookupSource: Send + Sync + 'static {
    /// Returns once the source works. It ends when the receiver is dropped. An error in between means
    /// that the source has trouble, and the next report that the trouble is over.
    fn open(
        &self,
        config: SourceConfig,
    ) -> impl Future<Output = AppResult<tokio::sync::mpsc::Receiver<AppResult<Observed>>>> + Send;
}

pub trait ActivityRepository: Send + Sync + 'static {
    fn network(&self, network: &NetworkIdentity) -> impl Future<Output = AppResult<i64>> + Send;
    /// Adds to what is already known about the same minutes.
    fn add(&self, network_id: i64, counts: &[ActivityCount]) -> impl Future<Output = AppResult<()>> + Send;
    /// In order of time.
    fn counts(
        &self,
        network_id: i64,
        since: i64,
    ) -> impl Future<Output = AppResult<Vec<ActivityCount>>> + Send;
    fn delete_before(&self, time: i64) -> impl Future<Output = AppResult<()>> + Send;
}
