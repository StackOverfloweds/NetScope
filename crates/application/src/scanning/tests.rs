#![allow(clippy::unwrap_used)]

use std::{
    collections::HashMap,
    sync::atomic::{AtomicU32, Ordering},
};

use ipnet::IpNet;
use netscope_domain::{
    device::{DeviceCategory, DeviceService, OpenPort, SeenBy, ServiceSource},
    network::DhcpStatus,
    scan::ScanProfile,
};

use super::*;
use crate::ports::{Announcement, Neighbor, ScanDetail};

const ROUTER: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 1);
const SILENT: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 20); // answers ARP but not ping
const GONE: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 40); // left shortly before the scan
const PRINTER: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 30);
const ME: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 10);

/// A small simulated network. Hosts answer only what they are configured to answer.
#[derive(Clone, Default)]
struct Lab(Arc<LabState>);

#[derive(Default)]
struct LabState {
    probes: AtomicU32,
    solicited: Mutex<HashMap<Ipv4Addr, Instant>>,
    saved: Mutex<Option<ScanOutcome>>,
    save_fails: bool,
    /// Since when the OS remembers `SILENT` and `GONE` from an earlier scan.
    remembers_since: Option<Instant>,
}

impl HostProbe for Lab {
    type Session = Lab;
    async fn open(&self, _: &ScanScope) -> (Lab, Vec<ProbeWarning>) {
        (self.clone(), vec![])
    }
}

impl ProbeSession for Lab {
    async fn ping(&self, ip: Ipv4Addr, timeout: Duration) -> Option<Duration> {
        self.0.probes.fetch_add(1, Ordering::Relaxed);
        if [ROUTER, PRINTER].contains(&ip) {
            sleep(Duration::from_millis(2)).await;
            return Some(Duration::from_millis(2));
        }
        sleep(timeout).await;
        None
    }

    async fn solicit(&self, ip: Ipv4Addr) -> Option<String> {
        self.0.probes.fetch_add(1, Ordering::Relaxed);
        self.0.solicited.lock().unwrap().insert(ip, Instant::now());
        None
    }

    async fn neighbors(&self) -> Vec<Neighbor> {
        let solicited = self.0.solicited.lock().unwrap();
        solicited
            .iter()
            .filter_map(|(ip, at)| {
                if let Some(since) = self.0.remembers_since
                    && [SILENT, GONE].contains(ip)
                {
                    let mac = Some("00:00:5e:00:53:99".to_owned());
                    // As in Linux: trusted for 30 s, then checked again once something is sent.
                    let state = if *at < since + Duration::from_secs(30) {
                        NeighborState::Remembered
                    } else if at.elapsed() < Duration::from_secs(6) {
                        NeighborState::Pending
                    } else if *ip == SILENT {
                        NeighborState::Confirmed
                    } else {
                        return None;
                    };
                    return Some(Neighbor { ip: *ip, mac, state });
                }
                let present = [ROUTER, SILENT, PRINTER].contains(ip);
                // The silent host answers late; absent hosts are given up after 3 seconds.
                let answered =
                    present && at.elapsed() >= Duration::from_millis(if *ip == SILENT { 2500 } else { 1 });
                if answered {
                    let mac = Some(format!("00:00:5e:00:53:{:02x}", ip.octets()[3]));
                    return Some(Neighbor { ip: *ip, mac, state: NeighborState::Confirmed });
                }
                let waiting = at.elapsed() < Duration::from_secs(3);
                waiting.then_some(Neighbor { ip: *ip, mac: None, state: NeighborState::Pending })
            })
            .collect()
    }
}

impl HostInspector for Lab {
    fn own_hostname(&self) -> Option<String> {
        Some("me".into())
    }
    fn vendor(&self, _: &str) -> Option<String> {
        Some("Example".into())
    }
    async fn mdns(&self, _: &ScanScope, listen: Duration) -> Vec<Announcement> {
        sleep(listen).await;
        let service = DeviceService {
            source: ServiceSource::Mdns,
            kind: "_ipp._tcp".into(),
            name: Some("Office".into()),
        };
        let outside = Ipv4Addr::new(10, 9, 9, 9);
        [PRINTER, outside]
            .map(|ip| Announcement { ip, hostname: Some("printer.local".into()), service: service.clone() })
            .to_vec()
    }
    async fn ssdp(&self, _: &ScanScope, _: Duration) -> Vec<Announcement> {
        vec![]
    }
    async fn dns_name(&self, _: &ScanScope, ip: Ipv4Addr) -> Option<String> {
        (ip == ROUTER).then(|| "router.lan".into())
    }
    async fn netbios_name(&self, _: &ScanScope, ip: Ipv4Addr) -> Option<String> {
        (ip == SILENT).then(|| "OFFICE-PC".into())
    }
    async fn open_port(&self, _: &ScanScope, ip: Ipv4Addr, port: u16, _: Duration) -> Option<OpenPort> {
        self.0.probes.fetch_add(1, Ordering::Relaxed);
        (ip == PRINTER && port == 9100).then_some(OpenPort { port, service: None, service_source: None })
    }
}

impl ScanRepository for Lab {
    async fn recover(&self) -> AppResult<()> {
        Ok(())
    }
    async fn begin(&self, scan: NewScan) -> AppResult<ScanSession> {
        assert_eq!(scan.gateway_mac.as_deref(), Some("00:00:5e:00:53:01"));
        Ok(ScanSession {
            id: 1,
            network_id: 1,
            target: scan.target,
            config: scan.config,
            status: ScanStatus::Running,
            started_at: 0,
            finished_at: None,
            hosts_total: scan.hosts_total,
            hosts_probed: 0,
            hosts_found: 0,
            error: None,
        })
    }
    async fn finish(&self, id: i64, outcome: ScanOutcome) -> AppResult<ScanSession> {
        if self.0.save_fails && outcome.status != ScanStatus::Failed {
            return Err(AppError::new(ErrorCode::DatabaseFailure, "disk full"));
        }
        let [profile, ..] = ScanProfile::builtin();
        let session = ScanSession {
            id,
            network_id: 1,
            target: String::new(),
            config: profile.config,
            status: outcome.status,
            started_at: 0,
            finished_at: Some(1),
            hosts_total: 0,
            hosts_probed: outcome.hosts_probed,
            hosts_found: outcome.hosts.len() as u32,
            error: outcome.error.clone(),
        };
        *self.0.saved.lock().unwrap() = Some(outcome);
        Ok(session)
    }
    async fn scans(&self) -> AppResult<Vec<ScanSession>> {
        Ok(vec![])
    }
    async fn scan_detail(&self, _: i64) -> AppResult<ScanDetail> {
        Err(AppError::new(ErrorCode::NotFound, ""))
    }
    async fn profiles(&self) -> AppResult<Vec<ScanProfile>> {
        Ok(vec![])
    }
    async fn save_custom_profile(&self, _: &ScanConfig) -> AppResult<()> {
        Ok(())
    }
}

fn interface() -> NetworkInterface {
    NetworkInterface {
        id: "eth0".into(),
        index: 2,
        name: "eth0".into(),
        description: None,
        kind: InterfaceKind::Ethernet,
        status: LinkStatus::Up,
        mac: Some("00:00:5e:00:53:0a".into()),
        ipv4: vec![format!("{ME}/24").parse::<IpNet>().unwrap().into()],
        ipv6: vec![],
        gateways: vec![ROUTER.into()],
        dns_servers: vec![],
        dhcp: DhcpStatus::Unknown,
        mtu: None,
        wifi: None,
    }
}

fn request(profile: &str) -> ScanRequest {
    ScanRequest { target: None, profile: profile.into(), custom: None, large_range_confirmed: false }
}

type Service = Arc<ScanService<Lab, Lab, Lab>>;

fn service(lab: &Lab) -> Service {
    Arc::new(ScanService::new(lab.clone(), lab.clone(), lab.clone(), |_| {}))
}

async fn wait_until_done(service: &Service) -> ScanState {
    loop {
        if let Slot::Idle(Some(current)) = &*service.slot() {
            return current.state.clone();
        }
        tokio::task::yield_now().await;
        sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(start_paused = true)]
async fn finds_and_identifies_every_host() {
    let lab = Lab::default();
    let service = service(&lab);
    let started = Instant::now();
    service.start(interface(), request("Detailed")).await.unwrap();
    let state = wait_until_done(&service).await;

    assert_eq!(state.scan.status, ScanStatus::Completed);
    assert!(started.elapsed() < Duration::from_secs(60), "{:?}", started.elapsed());
    let hosts: HashMap<_, _> = state.hosts.iter().map(|host| (host.ip, host)).collect();
    assert_eq!(hosts.len(), 4);
    assert_eq!(hosts[&ROUTER].category, DeviceCategory::Gateway);
    assert_eq!(hosts[&ROUTER].hostname.as_deref(), Some("router.lan"));
    assert_eq!(hosts[&SILENT].seen_by, [SeenBy::Arp].into());
    assert_eq!(hosts[&SILENT].hostname.as_deref(), Some("OFFICE-PC"));
    assert_eq!(hosts[&SILENT].rtt_us, None);
    assert_eq!(hosts[&PRINTER].category, DeviceCategory::Printer);
    assert_eq!(hosts[&PRINTER].open_ports.as_ref().unwrap().len(), 1);
    assert!(hosts[&ME].is_this_computer());
    let saved = lab.0.saved.lock().unwrap().take().unwrap();
    assert_eq!((saved.covered.len(), saved.hosts_probed), (254, 253));
}

#[tokio::test(start_paused = true)]
async fn respects_the_rate_limit() {
    let lab = Lab::default();
    let service = service(&lab);
    service.start(interface(), request("Gentle")).await.unwrap();
    let before = lab.0.probes.load(Ordering::Relaxed);
    sleep(Duration::from_secs(5)).await;
    let sent = lab.0.probes.load(Ordering::Relaxed) - before;
    assert!((90..=102).contains(&sent), "{sent} probes in 5 s at 20 per second");
}

#[tokio::test(start_paused = true)]
async fn cancelling_stops_quickly_and_keeps_what_was_found() {
    let lab = Lab::default();
    let service = service(&lab);
    service.start(interface(), request("Gentle")).await.unwrap();
    sleep(Duration::from_secs(4)).await;
    service.cancel();
    let cancelled = Instant::now();
    let state = wait_until_done(&service).await;
    assert!(cancelled.elapsed() < Duration::from_secs(2));
    assert_eq!(state.scan.status, ScanStatus::Cancelled);
    assert!(state.hosts.iter().any(|host| host.ip == ROUTER));
    // Nothing may be declared offline after an incomplete scan.
    assert!(lab.0.saved.lock().unwrap().as_ref().unwrap().covered.is_empty());
    let probes = lab.0.probes.load(Ordering::Relaxed);
    sleep(Duration::from_secs(5)).await;
    assert_eq!(lab.0.probes.load(Ordering::Relaxed), probes, "probes continued after cancelling");
}

#[tokio::test(start_paused = true)]
async fn only_one_scan_runs_at_a_time() {
    let service = service(&Lab::default());
    service.start(interface(), request("Gentle")).await.unwrap();
    let error = service.start(interface(), request("Gentle")).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::ScanRejected);
    service.cancel();
    wait_until_done(&service).await;
    assert!(service.start(interface(), request("Gentle")).await.is_ok());
}

#[tokio::test(start_paused = true)]
async fn refused_requests_send_nothing_and_leave_the_service_usable() {
    let lab = Lab::default();
    let service = service(&lab);
    let with_target = |target: &str| ScanRequest { target: Some(target.into()), ..request("Standard") };
    let down = NetworkInterface { status: LinkStatus::NoLink, ..interface() };
    for (interface, request, code) in [
        (interface(), with_target("8.8.8.0/24"), ErrorCode::ScanRejected),
        (interface(), with_target("192.168.0.0/16"), ErrorCode::ScanNeedsConfirmation),
        (interface(), request("Nope"), ErrorCode::ScanRejected),
        (interface(), request(CUSTOM_PROFILE), ErrorCode::ScanRejected),
        (down, request("Standard"), ErrorCode::ScanRejected),
    ] {
        assert_eq!(service.start(interface, request).await.unwrap_err().code, code);
    }
    assert_eq!(lab.0.probes.load(Ordering::Relaxed), 0);
    assert!(service.start(interface(), request("Gentle")).await.is_ok());
}

#[tokio::test(start_paused = true)]
async fn a_failed_save_is_reported() {
    let lab = Lab(Arc::new(LabState { save_fails: true, ..Default::default() }));
    let service = service(&lab);
    service.start(interface(), request("Standard")).await.unwrap();
    let state = wait_until_done(&service).await;
    assert_eq!(state.scan.status, ScanStatus::Failed);
    assert_eq!(state.scan.error.as_deref(), Some("disk full"));
}

#[tokio::test(start_paused = true)]
async fn a_device_that_just_left_is_not_reported_as_present() {
    let lab = Lab(Arc::new(LabState { remembers_since: Some(Instant::now()), ..LabState::default() }));
    let service = service(&lab);
    let started = Instant::now();
    service.start(interface(), request("Standard")).await.unwrap();
    let state = wait_until_done(&service).await;
    assert!(started.elapsed() < Duration::from_secs(60), "{:?}", started.elapsed());
    let found: Vec<_> = state.hosts.iter().map(|host| host.ip).collect();
    assert_eq!(found, [ROUTER, ME, SILENT, PRINTER]);
    assert!(lab.0.saved.lock().unwrap().as_ref().unwrap().covered.contains(&GONE));
}
