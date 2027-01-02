#![allow(clippy::unwrap_used)]

use std::{
    collections::HashMap,
    sync::atomic::{AtomicBool, Ordering},
};

use netscope_domain::{
    activity::ActivityCount,
    monitoring::MonitoringSettings,
    network::{DhcpStatus, InterfaceAddress, InterfaceKind, LinkStatus, ProbeWarning},
};

use super::*;
use crate::ports::{Neighbor, NetworkIdentity, ProbeSession, ScanScope};

const ME: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 10);
const GATEWAY: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 1);
const PHONE: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 20);

type Source = mpsc::Sender<AppResult<Vec<Lookup>>>;

struct Lab {
    is_connected: AtomicBool,
    source: Mutex<Option<Source>>,
    opened: Mutex<Vec<SourceConfig>>,
    secrets: Mutex<HashMap<String, String>>,
    saved: Mutex<Vec<ActivityCount>>,
    deleted_before: Mutex<Vec<i64>>,
}

fn interface() -> NetworkInterface {
    NetworkInterface {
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
        // The router already hands out this computer as the DNS server.
        dns_servers: vec![ME.into(), "127.0.0.53".parse().unwrap(), "fe80::1".parse().unwrap()],
        dhcp: DhcpStatus::Unknown,
        mtu: None,
        wifi: None,
    }
}

impl MonitorContext for &'static Lab {
    async fn settings(&self) -> AppResult<MonitoringSettings> {
        Ok(MonitoringSettings::default())
    }
    async fn interface(&self) -> AppResult<Option<NetworkInterface>> {
        Ok(self.is_connected.load(Ordering::Relaxed).then(interface))
    }
}

impl HostProbe for &'static Lab {
    type Session = &'static Lab;
    async fn open(&self, _: &ScanScope) -> (Self::Session, Vec<ProbeWarning>) {
        (self, vec![])
    }
}

impl ProbeSession for &'static Lab {
    async fn ping(&self, _: Ipv4Addr, _: Duration) -> Option<Duration> {
        None
    }
    async fn solicit(&self, _: Ipv4Addr) -> Option<String> {
        Some("02:00:00:00:00:01".into())
    }
    async fn neighbors(&self) -> Vec<Neighbor> {
        vec![]
    }
}

impl LookupSource for &'static Lab {
    async fn open(&self, config: SourceConfig) -> AppResult<mpsc::Receiver<AppResult<Vec<Lookup>>>> {
        self.opened.lock().unwrap().push(config);
        let (sender, receiver) = mpsc::channel(8);
        *self.source.lock().unwrap() = Some(sender);
        Ok(receiver)
    }
}

impl CredentialStore for &'static Lab {
    async fn save(&self, reference: &str, secret: &str) -> AppResult<bool> {
        self.secrets.lock().unwrap().insert(reference.into(), secret.into());
        Ok(true)
    }
    async fn load(&self, reference: &str) -> AppResult<Option<String>> {
        Ok(self.secrets.lock().unwrap().get(reference).cloned())
    }
    async fn delete(&self, _: &str) -> AppResult<()> {
        Ok(())
    }
}

impl ActivityRepository for &'static Lab {
    async fn network(&self, _: &NetworkIdentity) -> AppResult<i64> {
        Ok(1)
    }
    async fn add(&self, _: i64, counts: &[ActivityCount]) -> AppResult<()> {
        self.saved.lock().unwrap().extend_from_slice(counts);
        Ok(())
    }
    async fn counts(&self, _: i64, _: i64) -> AppResult<Vec<ActivityCount>> {
        Ok(self.saved.lock().unwrap().clone())
    }
    async fn delete_before(&self, time: i64) -> AppResult<()> {
        self.deleted_before.lock().unwrap().push(time);
        Ok(())
    }
}

type Service = ActivityService<&'static Lab, &'static Lab, &'static Lab, &'static Lab, &'static Lab>;

fn lab() -> (&'static Lab, Arc<Service>) {
    let lab: &'static Lab = Box::leak(Box::new(Lab {
        is_connected: AtomicBool::new(true),
        source: Mutex::default(),
        opened: Mutex::default(),
        secrets: Mutex::default(),
        saved: Mutex::default(),
        deleted_before: Mutex::default(),
    }));
    (lab, Arc::new(ActivityService::new(lab, lab, lab, lab, lab, |_| ())))
}

fn request(settings: ActivitySettings) -> ActivityRequest {
    ActivityRequest { settings, password: None, is_allowed: true }
}

impl Lab {
    async fn send(&self, lookups: AppResult<Vec<Lookup>>) {
        let source = self.source.lock().unwrap().clone().unwrap();
        source.send(lookups).await.unwrap();
    }
}

fn lookup(name: &str, at: i64) -> Lookup {
    Lookup { at, client: PHONE.into(), name: name.into() }
}

#[tokio::test(start_paused = true)]
async fn nothing_starts_without_permission() {
    let (lab, service) = lab();
    let refused =
        service.start(ActivityRequest { is_allowed: false, ..request(ActivitySettings::default()) }).await;
    assert_eq!(refused.unwrap_err().code, ErrorCode::ActivityRejected);
    assert!(lab.opened.lock().unwrap().is_empty());
    assert!(!service.state().is_running);
}

#[tokio::test(start_paused = true)]
async fn the_own_server_never_asks_itself() {
    let (lab, service) = lab();
    let state = service.start(request(ActivitySettings::default())).await.unwrap();
    assert_eq!(state.dns_server, Some(ME));
    let opened = lab.opened.lock().unwrap();
    let SourceConfig::OwnServer { upstreams, networks, .. } = &opened[0] else { panic!("wrong source") };
    assert_eq!(upstreams, &[IpAddr::from(GATEWAY)]);
    assert_eq!(networks.len(), 1);
}

#[tokio::test(start_paused = true)]
async fn requests_are_counted_without_their_full_names() {
    let (lab, service) = lab();
    service.start(request(ActivitySettings::default())).await.unwrap();
    let at = now_ms() / MINUTE_MS * MINUTE_MS;
    // IPv4 and IPv6 at the same time are one request.
    lab.send(Ok(vec![
        lookup("www.youtube.com", at),
        lookup("WWW.youtube.com", at + 20),
        lookup("i.ytimg.com", at + 50),
        lookup("secret-topic.example.com", at + 60),
        lookup("printer.local", at + 70),
    ]))
    .await;
    tokio::time::sleep(SAVE_EVERY * 2).await;
    let mut saved: Vec<_> =
        lab.saved.lock().unwrap().iter().map(|count| (count.label.clone(), count.requests)).collect();
    saved.sort();
    assert_eq!(saved, [("YouTube".into(), 2), ("example.com".into(), 1)]);
    assert_eq!(service.state().requests, 3);
}

#[tokio::test(start_paused = true)]
async fn stopping_saves_the_rest_and_closes_the_source() {
    let (lab, service) = lab();
    service.start(request(ActivitySettings::default())).await.unwrap();
    tokio::time::sleep(SAVE_EVERY / 2).await;
    lab.send(Ok(vec![lookup("www.tiktok.com", now_ms())])).await;
    tokio::time::sleep(Duration::from_millis(10)).await;
    service.stop();
    let source = lab.source.lock().unwrap().clone().unwrap();
    source.closed().await;
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert_eq!(lab.saved.lock().unwrap().len(), 1);
    assert_eq!(service.state(), ActivityState::default());
    service.start(request(ActivitySettings::default())).await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn trouble_shows_until_it_is_over() {
    let (lab, service) = lab();
    service.start(request(ActivitySettings::default())).await.unwrap();
    lab.send(Err(AppError::new(ErrorCode::ActivityFailed, "No answer"))).await;
    tokio::time::sleep(SAVE_EVERY).await;
    assert_eq!(service.state().warning.as_deref(), Some("No answer"));
    lab.send(Ok(vec![])).await;
    tokio::time::sleep(SAVE_EVERY).await;
    assert_eq!(service.state().warning, None);
}

#[tokio::test(start_paused = true)]
async fn leaving_the_network_ends_it() {
    let (lab, service) = lab();
    service.start(request(ActivitySettings::default())).await.unwrap();
    lab.is_connected.store(false, Ordering::Relaxed);
    tokio::time::sleep(SAVE_EVERY * (CHECK_NETWORK_EVERY + 1)).await;
    let state = service.state();
    assert!(!state.is_running && state.warning.is_some());
}

#[tokio::test(start_paused = true)]
async fn a_saved_password_only_goes_to_its_own_address() {
    let (lab, service) = lab();
    let at = |url: &str| ActivitySettings {
        source: ActivitySource::PiHole,
        url: url.into(),
        ..ActivitySettings::default()
    };
    let password = Some("made-up".to_owned());
    service.start(ActivityRequest { password, ..request(at("http://192.0.2.5")) }).await.unwrap();
    service.stop();
    service.start(request(at("http://192.0.2.5"))).await.unwrap();
    service.stop();
    service.start(request(at("http://192.0.2.66"))).await.unwrap();
    let sent: Vec<_> = lab
        .opened
        .lock()
        .unwrap()
        .iter()
        .map(|config| match config {
            SourceConfig::PiHole { password, .. } => password.clone(),
            _ => panic!("wrong source"),
        })
        .collect();
    assert_eq!(sent, ["made-up", "made-up", ""]);
}

#[tokio::test(start_paused = true)]
async fn old_activity_is_deleted_all_the_time() {
    let (lab, service) = lab();
    let settings = ActivitySettings { keep_days: 1, ..ActivitySettings::default() };
    service.start(request(settings)).await.unwrap();
    tokio::time::sleep(SAVE_EVERY * (MAINTAIN_EVERY * 2 + 1)).await;
    let deleted = lab.deleted_before.lock().unwrap();
    assert_eq!(deleted.len(), 3);
    assert!((now_ms() - DAY_MS - deleted[0]).abs() < MINUTE_MS);
}
