#![allow(clippy::unwrap_used)]

use std::net::Ipv4Addr;

use netscope_application::{
    ErrorCode,
    ports::{DeviceRepository, NewScan, ScanOutcome, ScanRepository},
};
use netscope_domain::{
    device::{
        Device, DeviceCategory, DeviceEventKind, DeviceService, DeviceStatus, HostObservation, OpenPort,
        SeenBy, ServiceSource,
    },
    scan::{ScanConfig, ScanProfile, ScanSession, ScanStatus},
};
use netscope_infrastructure::database::{Database, SqliteDeviceRepository, SqliteScanRepository};

struct Lab {
    scans: SqliteScanRepository,
    devices: SqliteDeviceRepository,
    _folder: tempfile::TempDir,
}

impl Lab {
    async fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let database = Database::open(&folder.path().join("netscope.db")).await.unwrap();
        Self {
            scans: SqliteScanRepository::new(database.clone()),
            devices: SqliteDeviceRepository::new(database),
            _folder: folder,
        }
    }

    async fn begin(&self, profile: usize, gateway_mac: &str) -> ScanSession {
        let config = ScanProfile::builtin()[profile].config.clone();
        let scan = NewScan {
            interface_id: "eth0".into(),
            network_cidr: "192.168.1.0/24".into(),
            network_label: None,
            gateway_ip: Some(ip(1)),
            gateway_mac: Some(gateway_mac.into()),
            target: "192.168.1.0/24".into(),
            config,
            hosts_total: 254,
        };
        self.scans.begin(scan).await.unwrap()
    }

    async fn scan_as(&self, profile: usize, status: ScanStatus, hosts: Vec<HostObservation>) -> ScanSession {
        let scan = self.begin(profile, "router").await;
        let covered = if status == ScanStatus::Completed { (1..=254).map(ip).collect() } else { vec![] };
        let outcome = ScanOutcome { status, hosts_probed: 254, hosts, covered, error: None };
        self.scans.finish(scan.id, outcome).await.unwrap()
    }

    async fn scan(&self, hosts: Vec<HostObservation>) -> ScanSession {
        self.scan_as(1, ScanStatus::Completed, hosts).await
    }

    async fn all(&self) -> Vec<Device> {
        let networks = self.devices.networks().await.unwrap();
        self.devices.devices(networks[0].id).await.unwrap()
    }

    async fn events(&self, device: &Device) -> Vec<DeviceEventKind> {
        let detail = self.devices.device(device.id).await.unwrap();
        detail.events.into_iter().rev().map(|event| event.kind).collect()
    }
}

fn ip(last: u8) -> Ipv4Addr {
    Ipv4Addr::new(192, 168, 1, last)
}

fn host(last: u8, mac: Option<&str>) -> HostObservation {
    let mut host = HostObservation { mac: mac.map(Into::into), ..HostObservation::new(ip(last)) };
    host.seen_by.insert(SeenBy::Arp);
    host
}

#[tokio::test]
async fn repeated_scans_do_not_duplicate_devices() {
    let lab = Lab::new().await;
    for _ in 0..3 {
        let scan = lab.scan(vec![host(1, Some("a")), host(2, Some("b"))]).await;
        assert_eq!((scan.status, scan.hosts_found), (ScanStatus::Completed, 2));
    }
    let devices = lab.all().await;
    assert_eq!(devices.len(), 2);
    assert_eq!(lab.events(&devices[0]).await, [DeviceEventKind::Discovered]);
    assert_eq!(lab.devices.device(devices[0].id).await.unwrap().sightings.len(), 3);
}

#[tokio::test]
async fn follows_a_device_that_leaves_returns_and_changes_address() {
    let lab = Lab::new().await;
    lab.scan(vec![host(1, Some("a")), host(2, Some("b"))]).await;
    let scan = lab.scan(vec![host(1, Some("a"))]).await;
    assert_eq!(lab.all().await[1].status, DeviceStatus::Offline);
    let detail = lab.scans.scan_detail(scan.id).await.unwrap();
    assert_eq!((detail.devices.len(), detail.disappeared.len()), (1, 1));

    let scan = lab.scan(vec![host(1, Some("a")), host(9, Some("b"))]).await;
    let devices = lab.all().await;
    assert_eq!((devices.len(), devices[1].status), (2, DeviceStatus::Online));
    assert_eq!(devices[1].ips, [ip(9)]);
    use DeviceEventKind::{Discovered, IpChanged, Offline, Online};
    assert_eq!(lab.events(&devices[1]).await, [Discovered, Offline, IpChanged, Online]);
    assert_eq!(lab.scans.scan_detail(scan.id).await.unwrap().appeared, [devices[1].id]);
}

#[tokio::test]
async fn a_cancelled_scan_marks_nobody_offline() {
    let lab = Lab::new().await;
    lab.scan(vec![host(1, Some("a")), host(2, Some("b"))]).await;
    let scan = lab.scan_as(1, ScanStatus::Cancelled, vec![host(1, Some("a"))]).await;
    assert!(lab.all().await.iter().all(|device| device.status == DeviceStatus::Online));
    let detail = lab.scans.scan_detail(scan.id).await.unwrap();
    assert_eq!((detail.compared_with, detail.disappeared.len()), (None, 0));
}

#[tokio::test]
async fn a_quick_scan_keeps_what_a_detailed_one_learned() {
    let lab = Lab::new().await;
    let port = |port| OpenPort { port, service: None, service_source: None };
    let printer = HostObservation {
        hostname: Some("office".into()),
        category: DeviceCategory::Printer,
        category_score: 90,
        open_ports: Some(vec![port(80), port(9100)]),
        services: [DeviceService { source: ServiceSource::Mdns, kind: "_ipp._tcp".into(), name: None }]
            .into(),
        ..host(5, Some("p"))
    };
    lab.scan_as(2, ScanStatus::Completed, vec![printer.clone()]).await;
    lab.scan(vec![host(5, Some("p"))]).await;
    let device = lab.all().await.remove(0);
    assert_eq!((device.category, device.category_score), (DeviceCategory::Printer, 90));
    assert_eq!(device.hostname.as_deref(), Some("office"));
    assert_eq!(device.open_ports.len(), 2);
    assert_eq!(lab.devices.device(device.id).await.unwrap().services.len(), 1);

    // A new port scan does replace the old result.
    lab.scan_as(
        2,
        ScanStatus::Completed,
        vec![HostObservation { open_ports: Some(vec![port(80)]), ..printer }],
    )
    .await;
    assert_eq!(lab.all().await[0].open_ports, [port(80)]);
}

#[tokio::test]
async fn learning_the_mac_later_keeps_the_same_device() {
    let lab = Lab::new().await;
    lab.scan(vec![host(5, None)]).await;
    let before = lab.all().await.remove(0);
    lab.scan(vec![host(5, Some("p"))]).await;
    let after = lab.all().await;
    assert_eq!(after.len(), 1);
    assert_eq!((after[0].id, after[0].macs.as_slice()), (before.id, ["p".to_owned()].as_slice()));
}

#[tokio::test]
async fn networks_with_equal_addresses_stay_separate() {
    let lab = Lab::new().await;
    let home = lab.begin(1, "router-home").await;
    let office = lab.begin(1, "router-office").await;
    assert_ne!(home.network_id, office.network_id);
    assert_eq!(lab.begin(1, "router-home").await.network_id, home.network_id);
}

#[tokio::test]
async fn corrections_by_the_user_survive_later_scans() {
    let lab = Lab::new().await;
    lab.scan(vec![host(5, Some("p"))]).await;
    let id = lab.all().await[0].id;
    lab.devices.correct(id, Some("  Front desk ".into()), Some(DeviceCategory::Camera)).await.unwrap();
    lab.scan(vec![HostObservation { category: DeviceCategory::Iot, ..host(5, Some("p")) }]).await;
    let device = lab.all().await.remove(0);
    assert_eq!(device.custom_name.as_deref(), Some("Front desk"));
    assert_eq!((device.category, device.category_is_manual), (DeviceCategory::Camera, true));
    assert_eq!(device.detected_category, DeviceCategory::Iot);

    lab.devices.correct(id, Some(" ".into()), None).await.unwrap();
    let device = lab.all().await.remove(0);
    assert_eq!((device.custom_name, device.category), (None, DeviceCategory::Iot));
    assert_eq!(lab.devices.correct(999, None, None).await.unwrap_err().code, ErrorCode::NotFound);
}

#[tokio::test]
async fn unfinished_scans_are_marked_after_a_restart() {
    let lab = Lab::new().await;
    lab.begin(1, "router").await;
    lab.scans.recover().await.unwrap();
    assert_eq!(lab.scans.scans().await.unwrap()[0].status, ScanStatus::Interrupted);
}

#[tokio::test]
async fn the_custom_profile_is_remembered() {
    let lab = Lab::new().await;
    assert_eq!(lab.scans.profiles().await.unwrap().len(), 3);
    for timeout_ms in [700, 900] {
        let config = ScanConfig {
            timeout_ms,
            excludes: vec!["192.168.1.50".into()],
            ..ScanProfile::builtin()[2].config.clone()
        };
        lab.scans.save_custom_profile(&config).await.unwrap();
        let profiles = lab.scans.profiles().await.unwrap();
        assert_eq!((profiles.len(), &profiles[3].config), (4, &config));
    }
}
