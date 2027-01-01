#![allow(clippy::unwrap_used)]

use std::{
    collections::HashSet,
    net::{IpAddr, Ipv4Addr},
    sync::atomic::{AtomicU64, Ordering},
};

use netscope_domain::{
    diagnostics::{SpeedResult, SpeedSource},
    monitoring::{History, HistoryRange, Rating},
    network::{DhcpStatus, InterfaceAddress, InterfaceKind, LinkStatus, NetworkInterface, ProbeWarning},
};

use super::*;
use crate::ports::{DnsAnswer, Metric, Neighbor, ProbeSession};

const ME: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 10);
const GATEWAY: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 1);
const PRINTER: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 30);
const INTERNET: Ipv4Addr = Ipv4Addr::new(1, 1, 1, 1);
const SECOND: Duration = Duration::from_secs(1);

struct Lab {
    settings: Mutex<MonitoringSettings>,
    online: Mutex<HashSet<Ipv4Addr>>,
    has_dns: bool,
    is_connected: Mutex<bool>,
    /// Every n-th ping gets lost.
    loses: AtomicU64,
    pings: AtomicU64,
    events: Mutex<Vec<MonitorEvent>>,
    samples: Mutex<Vec<NewSample>>,
    sessions: Mutex<Vec<NetworkIdentity>>,
    paused: Mutex<Vec<bool>>,
}

impl MonitorContext for &'static Lab {
    async fn settings(&self) -> AppResult<MonitoringSettings> {
        Ok(self.settings.lock().unwrap().clone())
    }
    async fn interface(&self) -> AppResult<Option<NetworkInterface>> {
        Ok(self.is_connected.lock().unwrap().then(|| NetworkInterface {
            id: "eth0".into(),
            index: 2,
            name: "eth0".into(),
            description: None,
            kind: InterfaceKind::Ethernet,
            status: LinkStatus::Up,
            mac: None,
            ipv4: vec![InterfaceAddress::from(ipnet::IpNet::new(ME.into(), 24).unwrap())],
            ipv6: vec![],
            gateways: vec![GATEWAY.into()],
            dns_servers: vec![GATEWAY.into()],
            dhcp: DhcpStatus::Unknown,
            mtu: None,
            wifi: None,
        }))
    }
}

impl HostProbe for &'static Lab {
    type Session = &'static Lab;
    async fn open(&self, _: &ScanScope) -> (Self::Session, Vec<ProbeWarning>) {
        (self, vec![])
    }
}

impl ProbeSession for &'static Lab {
    async fn ping(&self, ip: Ipv4Addr, timeout: Duration) -> Option<Duration> {
        let number = self.pings.fetch_add(1, Ordering::Relaxed) + 1;
        let loses = self.loses.load(Ordering::Relaxed);
        if self.online.lock().unwrap().contains(&ip) && (loses == 0 || !number.is_multiple_of(loses)) {
            return Some(Duration::from_millis(4));
        }
        tokio::time::sleep(timeout).await;
        None
    }
    async fn solicit(&self, _: Ipv4Addr) -> Option<String> {
        Some("02:00:00:00:00:01".into())
    }
    async fn neighbors(&self) -> Vec<Neighbor> {
        vec![]
    }
}

impl NetworkTester for &'static Lab {
    async fn addresses(&self, _: &str) -> Result<Vec<IpAddr>, String> {
        Ok(vec![])
    }
    async fn ask_dns(&self, _: IpAddr, _: &str, _: Duration) -> DnsAnswer {
        let addresses = if self.has_dns { Ok(vec![]) } else { Err("No answer".into()) };
        DnsAnswer { time: self.has_dns.then(|| Duration::from_millis(7)), addresses }
    }
    async fn hostname(&self, _: &NetworkInterface, _: Ipv4Addr) -> Option<String> {
        None
    }
    async fn connects(&self, _: Ipv4Addr, _: u16, _: Duration) -> bool {
        false
    }
    async fn speed(&self, _: &SpeedSource, _: &(impl Fn(SpeedResult) + Send + Sync)) -> AppResult<()> {
        Ok(())
    }
}

impl TrafficMeter for &'static Lab {
    /// 1000 bytes received and 500 sent for every ping.
    fn counters(&self, _: &NetworkInterface) -> Option<Counters> {
        let now = self.pings.load(Ordering::Relaxed);
        Some(Counters { received: now * 1000, sent: now * 500 })
    }
}

impl MonitorRepository for &'static Lab {
    async fn recover(&self) -> AppResult<()> {
        Ok(())
    }
    async fn begin_session(&self, network: &NetworkIdentity, _: u32) -> AppResult<(i64, i64)> {
        self.sessions.lock().unwrap().push(network.clone());
        Ok((1, 1))
    }
    async fn set_paused(&self, is_paused: bool) -> AppResult<()> {
        self.paused.lock().unwrap().push(is_paused);
        Ok(())
    }
    async fn end_sessions(&self) -> AppResult<()> {
        Ok(())
    }
    async fn add_target(&self, _: i64, kind: TargetKind, _: Option<i64>, _: &str) -> AppResult<i64> {
        Ok(kind as i64)
    }
    async fn monitored(&self, _: i64) -> AppResult<Vec<(i64, Ipv4Addr)>> {
        Ok(vec![(5, PRINTER), (6, GATEWAY)])
    }
    async fn set_monitored(&self, _: i64, _: bool) -> AppResult<()> {
        Ok(())
    }
    async fn record(&self, _: i64, _: i64, samples: &[NewSample], events: &[MonitorEvent]) -> AppResult<()> {
        self.samples.lock().unwrap().extend_from_slice(samples);
        self.events.lock().unwrap().extend_from_slice(events);
        Ok(())
    }
    async fn maintain(&self, _: i64, _: u32, _: bool) -> AppResult<()> {
        Ok(())
    }
    async fn latest_download(&self, _: i64) -> AppResult<Option<u64>> {
        Ok(None)
    }
    async fn history(&self, _: i64, _: TargetKind, _: Option<i64>, _: HistoryRange) -> AppResult<History> {
        Ok(History::default())
    }
    async fn events(&self, _: i64) -> AppResult<Vec<MonitorEvent>> {
        Ok(vec![])
    }
}

type Service = Arc<MonitorService<&'static Lab, &'static Lab, &'static Lab, &'static Lab, &'static Lab>>;

fn start(online: &[Ipv4Addr]) -> (Service, &'static Lab) {
    let lab: &'static Lab = Box::leak(Box::new(Lab {
        settings: Mutex::default(),
        online: Mutex::new(online.iter().copied().collect()),
        has_dns: true,
        is_connected: Mutex::new(true),
        loses: AtomicU64::new(0),
        pings: AtomicU64::new(0),
        events: Mutex::default(),
        samples: Mutex::default(),
        sessions: Mutex::default(),
        paused: Mutex::default(),
    }));
    let service = Arc::new(MonitorService::new(lab, lab, lab, lab, lab, |_| ()));
    service.start();
    (service, lab)
}

fn up(service: &Service, kind: TargetKind) -> Option<bool> {
    service.state().targets.iter().find(|target| target.kind == kind).unwrap().is_up
}

const ALL: [Ipv4Addr; 3] = [GATEWAY, PRINTER, INTERNET];

#[tokio::test(start_paused = true)]
async fn notices_an_outage_and_the_recovery_within_three_intervals() {
    let (service, lab) = start(&ALL);
    tokio::time::sleep(SECOND * 21).await;
    assert!(lab.events.lock().unwrap().is_empty(), "being there at the start is no event");
    assert_eq!(service.state().health.unwrap().rating, Rating::Excellent);

    lab.online.lock().unwrap().clear();
    tokio::time::sleep(SECOND * 15).await;
    for kind in [TargetKind::Gateway, TargetKind::Internet, TargetKind::Device] {
        assert_eq!(up(&service, kind), Some(false), "{kind:?}");
    }
    assert_eq!(service.state().health.unwrap().rating, Rating::Critical);

    lab.online.lock().unwrap().extend(ALL);
    tokio::time::sleep(SECOND * 15).await;
    let events = lab.events.lock().unwrap().clone();
    assert_eq!(events.len(), 6);
    assert!(events[..3].iter().all(|event| !event.is_recovery));
    assert!(events[3..].iter().all(|event| event.is_recovery && event.lasted_ms.is_some()));
    assert_eq!(events.iter().filter(|event| event.device_id == Some(5)).count(), 2);
}

#[tokio::test(start_paused = true)]
async fn lost_packets_are_loss_but_no_outage() {
    let (service, lab) = start(&ALL);
    lab.loses.store(5, Ordering::Relaxed);
    tokio::time::sleep(SECOND * 600).await;
    assert!(lab.events.lock().unwrap().is_empty());
    let state = service.state();
    let internet = state.targets.iter().find(|target| target.kind == TargetKind::Internet).unwrap();
    assert_eq!(internet.summary.sent, 60);
    assert!(internet.summary.received < 60);
    assert!(state.health.unwrap().rating < Rating::Good);
}

#[tokio::test(start_paused = true)]
async fn a_gateway_that_ignores_pings_is_no_outage() {
    let (service, lab) = start(&[INTERNET]);
    tokio::time::sleep(SECOND * 60).await;
    assert_eq!(up(&service, TargetKind::Gateway), Some(true));
    let state = service.state();
    let gateway = state.targets.iter().find(|target| target.kind == TargetKind::Gateway).unwrap();
    assert_eq!((gateway.summary.sent, gateway.last_us), (0, None));
    assert_eq!(state.health.unwrap().rating, Rating::Excellent);
    assert!(lab.events.lock().unwrap().iter().all(|event| event.device_id == Some(5)));
}

#[tokio::test(start_paused = true)]
async fn a_lost_connection_says_nothing_about_what_is_behind_it() {
    let (service, lab) = start(&ALL);
    tokio::time::sleep(SECOND * 6).await;
    *lab.is_connected.lock().unwrap() = false;
    tokio::time::sleep(SECOND * 6).await;
    assert_eq!(up(&service, TargetKind::Interface), Some(false));
    assert_eq!(up(&service, TargetKind::Gateway), None);
    *lab.is_connected.lock().unwrap() = true;
    tokio::time::sleep(SECOND * 6).await;
    let events = lab.events.lock().unwrap().clone();
    assert_eq!(events.iter().map(|event| event.target).collect::<Vec<_>>(), [TargetKind::Interface; 2]);
    assert_eq!(lab.sessions.lock().unwrap().len(), 1, "the same network goes on");
}

#[tokio::test(start_paused = true)]
async fn a_pause_sends_nothing_until_it_ends() {
    let (service, lab) = start(&ALL);
    tokio::time::sleep(SECOND * 6).await;
    service.pause();
    tokio::time::sleep(SECOND).await;
    let pings = lab.pings.load(Ordering::Relaxed);
    tokio::time::sleep(SECOND * 600).await;
    assert_eq!((lab.pings.load(Ordering::Relaxed), service.state().status), (pings, MonitorStatus::Paused));
    service.start();
    tokio::time::sleep(SECOND).await;
    assert!(lab.pings.load(Ordering::Relaxed) > pings);
    assert_eq!(*lab.paused.lock().unwrap(), [true, false]);

    service.stop();
    tokio::time::sleep(SECOND).await;
    let pings = lab.pings.load(Ordering::Relaxed);
    tokio::time::sleep(SECOND * 600).await;
    assert_eq!((lab.pings.load(Ordering::Relaxed), service.state().status), (pings, MonitorStatus::Stopped));
    service.start();
    tokio::time::sleep(SECOND).await;
    assert!(lab.pings.load(Ordering::Relaxed) > pings, "can be started again");
}

#[tokio::test(start_paused = true)]
async fn a_new_interval_applies_at_once() {
    let (service, lab) = start(&ALL);
    lab.settings.lock().unwrap().interval_seconds = 3600;
    service.reload();
    tokio::time::sleep(SECOND * 60).await;
    let pings = lab.pings.load(Ordering::Relaxed);
    *lab.settings.lock().unwrap() =
        MonitoringSettings { interval_seconds: 2, checks_internet: false, ..Default::default() };
    service.reload();
    tokio::time::sleep(SECOND * 20).await;
    assert!(lab.pings.load(Ordering::Relaxed) >= pings + 16);
    assert!(service.state().targets.iter().all(|target| target.kind != TargetKind::Internet));
}

#[tokio::test(start_paused = true)]
async fn measures_traffic_only_between_two_checks() {
    let (_, lab) = start(&ALL);
    tokio::time::sleep(SECOND).await;
    let traffic = || -> Vec<f64> {
        let samples = lab.samples.lock().unwrap();
        samples.iter().filter(|sample| sample.metric == Metric::Received).map(|s| s.value.unwrap()).collect()
    };
    assert_eq!(traffic(), Vec::<f64>::new());
    tokio::time::sleep(SECOND * 5).await;
    // Three pings in five seconds.
    assert_eq!(traffic(), [3.0 * 1000.0 * 8.0 / 5.0]);
}

#[tokio::test(start_paused = true)]
async fn a_whole_day_needs_no_more_memory_than_an_hour() {
    let (service, lab) = start(&ALL);
    lab.loses.store(7, Ordering::Relaxed);
    for _ in 0..24 {
        tokio::time::sleep(SECOND * 3600).await;
        lab.samples.lock().unwrap().clear();
        assert!(service.state().targets.iter().all(|target| target.summary.sent <= WINDOW as u32));
    }
    // One check every five seconds, or a bit later when a ping got lost.
    assert!(lab.pings.load(Ordering::Relaxed) > 24 * 720 * 3);
}
