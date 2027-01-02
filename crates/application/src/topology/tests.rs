#![allow(clippy::unwrap_used)]

use std::{
    collections::HashMap,
    sync::{
        Mutex as StdMutex,
        atomic::{AtomicU8, Ordering},
    },
};

use netscope_domain::{
    device::{DeviceCategory, DeviceDetail, DeviceStatus},
    network::{DhcpStatus, LinkStatus, ProbeWarning, WifiInfo},
    topology::{Observation, RemoteDevice},
};

use super::*;
use crate::ports::{HopReply, Neighbor, SnmpReport};

const ME: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 10);
/// The OS is still waiting for the MAC address.
const UNANSWERED: &str = "";
const GATEWAY: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 1);

/// Answers as configured, and records what it was asked.
#[derive(Default)]
struct Lab {
    dialing: Option<Ipv4Addr>,
    /// Devices in other networks, and how many steps away they are.
    distances: HashMap<Ipv4Addr, u8>,
    /// Addresses that changed hands or fell silent.
    answers: HashMap<Ipv4Addr, Option<&'static str>>,
    is_locked: bool,
    hops: Vec<Option<Ipv4Addr>>,
    most_hops_asked: AtomicU8,
    audit: StdMutex<Vec<String>>,
    asked_snmp: StdMutex<Vec<Ipv4Addr>>,
    facts: StdMutex<HashMap<String, Vec<Fact>>>,
    secrets: StdMutex<HashMap<String, String>>,
    targets: Vec<(i64, String)>,
    profiles: StdMutex<Vec<SnmpProfile>>,
}

impl HostProbe for &'static Lab {
    type Session = &'static Lab;
    async fn open(&self, _: &ScanScope) -> (Self::Session, Vec<ProbeWarning>) {
        (self, vec![])
    }
}

impl ProbeSession for &'static Lab {
    async fn ping(&self, ip: Ipv4Addr, _: Duration) -> Option<Duration> {
        (self.answers.get(&ip) != Some(&None)).then_some(Duration::ZERO)
    }
    async fn solicit(&self, _: Ipv4Addr) -> Option<String> {
        None
    }
    async fn neighbors(&self) -> Vec<Neighbor> {
        let known = |(ip, id)| match self.answers.get(&ip) {
            Some(Some(UNANSWERED)) => Neighbor { ip, mac: None, state: NeighborState::Pending },
            Some(Some(other)) => Neighbor { ip, mac: Some((*other).into()), state: NeighborState::Confirmed },
            // What the OS remembers is the old, matching address.
            Some(None) => Neighbor { ip, mac: Some(mac(id)), state: NeighborState::Remembered },
            None => Neighbor { ip, mac: Some(mac(id)), state: NeighborState::Confirmed },
        };
        [GATEWAY, ME].into_iter().zip(1..).map(known).collect()
    }
}

impl PathProbe for &'static Lab {
    async fn hop(&self, source: Ipv4Addr, _: Ipv4Addr, ttl: u8, _: Duration) -> Option<HopReply> {
        assert_eq!(source, ME);
        self.most_hops_asked.fetch_max(ttl, Ordering::Relaxed);
        let from = (*self.hops.get(usize::from(ttl) - 1)?)?;
        Some(HopReply { from, reached_target: from == TRACE_TARGET, rtt: Duration::from_millis(1) })
    }

    async fn reaches(&self, _: Ipv4Addr, target: Ipv4Addr, ttl: u8, _: Duration) -> Option<Duration> {
        self.distances.get(&target).filter(|distance| ttl >= **distance).map(|_| Duration::from_millis(1))
    }
    async fn pppoe_router(&self, _: Ipv4Addr, _: Ipv4Addr, _: Duration) -> Option<Ipv4Addr> {
        self.dialing
    }
    async fn lldp(&self, _: &NetworkInterface) -> Reading<Vec<RemoteDevice>> {
        Reading::Unavailable { message: "no".into(), remediation: None }
    }
}

impl SnmpReader for &'static Lab {
    async fn read(&self, ip: Ipv4Addr, _: &SnmpCredential) -> Reading<SnmpReport> {
        self.asked_snmp.lock().unwrap().push(ip);
        Reading::Found(SnmpReport { ports: vec![("1".into(), vec!["x".into()])], ..Default::default() })
    }
}

impl CredentialStore for &'static Lab {
    async fn save(&self, reference: &str, secret: &str) -> AppResult<bool> {
        self.secrets.lock().unwrap().insert(reference.into(), secret.into());
        Ok(true)
    }
    async fn load(&self, reference: &str) -> AppResult<Option<String>> {
        if self.is_locked {
            return Err(crate::AppError::new(ErrorCode::CredentialsUnavailable, "Locked"));
        }
        Ok(self.secrets.lock().unwrap().get(reference).cloned())
    }
    async fn delete(&self, reference: &str) -> AppResult<()> {
        self.secrets.lock().unwrap().remove(reference);
        Ok(())
    }
}

impl TopologyRepository for &'static Lab {
    async fn audit(&self, action: &str, target: &str) -> AppResult<()> {
        self.audit.lock().unwrap().push(format!("{action} {target}"));
        Ok(())
    }
    async fn observations(&self, _: i64) -> AppResult<Vec<Observation>> {
        let facts = self.facts.lock().unwrap();
        Ok(facts.values().flatten().map(|fact| Observation { fact: fact.clone(), observed_at: 0 }).collect())
    }
    async fn replace_facts(&self, _: i64, source: &str, facts: &[Fact]) -> AppResult<()> {
        self.facts.lock().unwrap().insert(source.into(), facts.to_vec());
        Ok(())
    }
    async fn sync(&self, _: i64, _: &mut TopologyMap) -> AppResult<()> {
        Ok(())
    }
    async fn place(&self, _: i64, _: Option<&str>, _: Option<Position>) -> AppResult<()> {
        Ok(())
    }
    async fn set_link(&self, _: i64, _: i64, _: i64, _: Option<ConnectionType>) -> AppResult<()> {
        Ok(())
    }
    async fn identify(&self, _: i64, _: DeviceCategory, _: &str) -> AppResult<()> {
        Ok(())
    }
    async fn snmp_profiles(&self) -> AppResult<Vec<SnmpProfile>> {
        Ok(self.profiles.lock().unwrap().clone())
    }
    async fn add_snmp_profile(&self, name: &str, version: &str, _: &str) -> AppResult<()> {
        if name == "broken" {
            return Err(AppError::new(ErrorCode::DatabaseFailure, "disk full"));
        }
        let profile = SnmpProfile { id: 1, name: name.into(), version: version.into(), device_ids: vec![] };
        self.profiles.lock().unwrap().push(profile);
        Ok(())
    }
    async fn delete_snmp_profile(&self, _: i64) -> AppResult<String> {
        Ok(String::new())
    }
    async fn assign_snmp_profile(&self, _: i64, _: Option<i64>) -> AppResult<()> {
        Ok(())
    }
    async fn snmp_targets(&self, _: i64) -> AppResult<Vec<(i64, String)>> {
        Ok(self.targets.clone())
    }
}

impl DeviceRepository for &'static Lab {
    async fn networks(&self) -> AppResult<Vec<KnownNetwork>> {
        Ok(vec![KnownNetwork {
            id: 1,
            label: None,
            cidr: "192.168.1.0/24".into(),
            gateway_ip: Some(GATEWAY.to_string()),
            gateway_mac: Some(mac(1)),
            last_scan_at: Some(0),
        }])
    }
    async fn devices(&self, _: i64) -> AppResult<Vec<Device>> {
        let mut remote: Vec<_> = self.distances.keys().copied().collect();
        remote.sort();
        Ok([GATEWAY, ME].into_iter().chain(remote).zip(1..).map(|(ip, id)| device(id, ip)).collect())
    }
    async fn device(&self, _: i64) -> AppResult<DeviceDetail> {
        unreachable!("not used by the map")
    }
    async fn correct(&self, _: i64, _: Option<String>, _: Option<DeviceCategory>) -> AppResult<()> {
        unreachable!("not used by the map")
    }
}

fn mac(id: i64) -> String {
    format!("00:00:5e:00:53:{id:02x}")
}

fn device(id: i64, ip: Ipv4Addr) -> Device {
    Device {
        id,
        network_id: 1,
        custom_name: None,
        hostname: None,
        hostname_source: None,
        vendor: None,
        category: DeviceCategory::Unknown,
        category_is_manual: false,
        detected_category: DeviceCategory::Unknown,
        category_score: 0,
        category_evidence: vec![],
        os_name: None,
        os_evidence: None,
        status: DeviceStatus::Online,
        is_this_computer: ip == ME,
        last_rtt_us: None,
        first_seen_at: 0,
        last_seen_at: 0,
        ips: vec![ip],
        macs: vec![mac(id)],
        has_randomized_mac: false,
        open_ports: vec![],
    }
}

fn interface() -> NetworkInterface {
    NetworkInterface {
        id: "wlan0".into(),
        index: 2,
        name: "wlan0".into(),
        description: None,
        kind: InterfaceKind::Wifi,
        status: LinkStatus::Up,
        mac: None,
        ipv4: vec!["192.168.1.10/24".parse::<ipnet::IpNet>().unwrap().into()],
        ipv6: vec![],
        gateways: vec![GATEWAY.into()],
        dns_servers: vec![],
        dhcp: DhcpStatus::Unknown,
        mtu: None,
        wifi: Some(WifiInfo {
            ssid: Some("Example".into()),
            bssid: Some("00:00:5e:00:53:01".into()),
            signal_percent: None,
            frequency_mhz: None,
        }),
    }
}

type Service =
    TopologyService<&'static Lab, &'static Lab, &'static Lab, &'static Lab, &'static Lab, &'static Lab>;

fn service(lab: Lab) -> (&'static Lab, Service) {
    let lab: &'static Lab = Box::leak(Box::new(lab));
    (lab, TopologyService::new(lab, lab, lab, lab, lab, lab))
}

fn community(community: &str) -> SnmpCredential {
    SnmpCredential::V2c { community: community.into() }
}

#[tokio::test]
async fn tracing_stops_at_the_first_public_router() {
    let public = Ipv4Addr::new(203, 0, 113, 1);
    let hops = vec![Some(GATEWAY), Some([10, 0, 0, 1].into()), Some(public), Some(TRACE_TARGET)];
    let (lab, service) = service(Lab { hops: hops.clone(), dialing: Some(GATEWAY), ..Default::default() });
    let reports = service.collect(1, &interface(), true).await.unwrap();
    assert_eq!(reports[0].outcome, SourceOutcome::Found);
    assert_eq!(lab.most_hops_asked.load(Ordering::Relaxed), 3);
    assert_eq!(
        lab.facts.lock().unwrap()["trace"],
        [Fact::Trace { hops: hops[..3].to_vec() }, Fact::DialsProvider { router: GATEWAY }]
    );
    let map = service.map(1, 72).await.unwrap();
    assert!(map.nodes.iter().all(|node| node.id != "hop:10.0.0.1"));
}

#[tokio::test]
async fn devices_in_other_networks_get_the_router_in_front_of_them() {
    let (main, far, silent) = ([10, 0, 0, 1].into(), [10, 0, 1, 5].into(), [10, 0, 2, 5].into());
    let other_side = [10, 0, 0, 9].into();
    let (lab, service) = service(Lab {
        hops: vec![None, Some(main)],
        distances: [(main, 2), (other_side, 1), (far, 3), (silent, 9)].into(),
        ..Lab::default()
    });
    let reports = service.collect(1, &interface(), false).await.unwrap();
    assert!(reports.iter().any(|report| report.message == "3 of 4 devices placed"));
    let mut facts = lab.facts.lock().unwrap()["behind"].clone();
    facts.sort_by_key(|fact| format!("{fact:?}"));
    let behind = |device_id, router, is_router| Fact::Behind { device_id, router, is_router };
    let expected = [behind(3, GATEWAY, false), behind(4, GATEWAY, true), behind(5, main, false)];
    assert_eq!(facts, expected);
}

#[tokio::test]
async fn without_permission_nothing_is_sent_to_the_internet() {
    let (lab, service) = service(Lab { hops: vec![Some(GATEWAY)], ..Default::default() });
    service.collect(1, &interface(), false).await.unwrap();
    assert_eq!(lab.most_hops_asked.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn a_silent_trace_keeps_the_earlier_result_and_ends_early() {
    let (lab, service) = service(Lab::default());
    lab.facts.lock().unwrap().insert("trace".into(), vec![Fact::Trace { hops: vec![Some(GATEWAY)] }]);
    let reports = service.collect(1, &interface(), true).await.unwrap();
    assert_eq!(reports[0].outcome, SourceOutcome::Nothing);
    assert_eq!(usize::from(lab.most_hops_asked.load(Ordering::Relaxed)), MOST_SILENT_HOPS);
    assert_eq!(lab.facts.lock().unwrap()["trace"].len(), 1);
}

#[tokio::test]
async fn snmp_is_only_sent_to_devices_the_user_chose() {
    let secret = serde_json::to_string(&community("example")).unwrap();
    let (lab, service) = service(Lab {
        targets: vec![(1, "a".into()), (2, "lost".into())],
        secrets: StdMutex::new([("a".to_owned(), secret)].into()),
        ..Default::default()
    });
    let reports = service.collect(1, &interface(), false).await.unwrap();
    assert_eq!(*lab.asked_snmp.lock().unwrap(), [GATEWAY]);
    assert_eq!(*lab.audit.lock().unwrap(), [format!("snmp_read {GATEWAY}")]);
    let snmp: Vec<_> = reports.iter().filter(|report| report.name.starts_with("SNMP")).collect();
    assert_eq!(snmp[0].outcome, SourceOutcome::Found);
    assert!(snmp[1].message.contains("gone") && snmp[1].remediation.is_some());
}

#[tokio::test]
async fn a_locked_password_storage_does_not_stop_the_other_sources() {
    let (lab, service) = service(Lab { is_locked: true, targets: vec![(1, "a".into())], ..Lab::default() });
    let reports = service.collect(1, &interface(), true).await.unwrap();
    assert!(reports.iter().any(|report| report.name.starts_with("SNMP") && report.message == "Locked"));
    assert!(reports.len() > 2);
    assert!(lab.asked_snmp.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_password_is_never_sent_to_another_device_with_the_same_address() {
    let secret = serde_json::to_string(&community("example")).unwrap();
    for (answer, reason) in [(Some("00:00:5e:00:53:99"), "another device"), (None, "does not answer")] {
        let (lab, service) = service(Lab {
            answers: [(ME, answer)].into(),
            targets: vec![(2, "a".into())],
            secrets: StdMutex::new([("a".to_owned(), secret.clone())].into()),
            ..Lab::default()
        });
        let reports = service.collect(1, &interface(), false).await.unwrap();
        assert!(reports.iter().any(|report| report.message.contains(reason)));
        assert!(lab.asked_snmp.lock().unwrap().is_empty());
    }
}

#[tokio::test(start_paused = true)]
async fn nothing_is_collected_unless_the_gateway_is_the_known_one() {
    let remembered = service(Lab { answers: [(GATEWAY, None)].into(), ..Lab::default() }).1;
    assert!(remembered.collect(1, &interface(), false).await.is_ok());
    for answer in ["00:00:5e:00:53:99", UNANSWERED] {
        let (lab, service) = service(Lab { answers: [(GATEWAY, Some(answer))].into(), ..Lab::default() });
        let error = service.collect(1, &interface(), true).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::TopologyRejected);
        assert_eq!(lab.most_hops_asked.load(Ordering::Relaxed), 0);
        assert!(lab.facts.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn another_network_cannot_be_updated_from_here() {
    let (_, service) = service(Lab::default());
    let elsewhere = NetworkInterface { gateways: vec!["192.168.1.254".parse().unwrap()], ..interface() };
    let error = service.collect(1, &elsewhere, true).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::TopologyRejected);
}

#[tokio::test]
async fn profiles_are_checked_and_leave_no_secret_behind_when_saving_fails() {
    let (lab, service) = service(Lab::default());
    for (name, credential) in [
        (" ", community("x")),
        ("a", community("")),
        (
            "b",
            SnmpCredential::V3 {
                username: "u".into(),
                auth: Some(crate::ports::SnmpAuth::Sha256),
                auth_password: "short".into(),
                cipher: None,
                cipher_password: String::new(),
            },
        ),
    ] {
        let error = service.add_snmp_profile(name, &credential).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::TopologyRejected);
    }
    assert!(service.add_snmp_profile("broken", &community("x")).await.is_err());
    assert!(lab.secrets.lock().unwrap().is_empty());
    assert!(service.add_snmp_profile(" office ", &community("x")).await.unwrap());
    assert!(service.add_snmp_profile("office", &community("x")).await.is_err());
}

#[test]
fn secrets_are_not_printed() {
    assert!(!format!("{:?}", community("hunter2")).contains("hunter2"));
}

#[tokio::test]
async fn finds_the_own_routers_without_storing_anything() {
    let (main, provider) = (Ipv4Addr::new(10, 0, 0, 1), Ipv4Addr::new(10, 9, 0, 1));
    let hops = vec![Some(GATEWAY), Some(main), Some(provider), Some([203, 0, 113, 1].into())];
    let (lab, service) = service(Lab { hops, dialing: Some(main), ..Default::default() });
    assert_eq!(service.find_routers(&interface(), None).await, [GATEWAY, main]);
    assert!(lab.facts.lock().unwrap().is_empty());
    let offline = NetworkInterface { gateways: vec![], ..interface() };
    assert!(service.find_routers(&offline, None).await.is_empty());
}
