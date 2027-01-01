#![allow(clippy::unwrap_used)]

use std::collections::{HashMap, HashSet};

use netscope_domain::{
    diagnostics::{CheckResult, LanDirection, PingResult, SpeedPhase, SpeedResult, TraceResult, Verdict},
    network::{DhcpStatus, InterfaceAddress, LinkStatus, ProbeWarning},
    topology::RemoteDevice,
};

use super::*;
use crate::ports::{DnsAnswer, HopReply, Neighbor, ProbeSession, Reading};

const ME: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 10);
const GATEWAY: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 1);
const PRINTER: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 30);
const INTERNET: Ipv4Addr = Ipv4Addr::new(1, 1, 1, 1);
const SITE: Ipv4Addr = Ipv4Addr::new(203, 0, 113, 5);
const OWN_DNS: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 53));
const OTHER_DNS: IpAddr = IpAddr::V4(INTERNET);

#[derive(Default)]
struct Lab {
    /// Addresses that answer pings.
    online: HashSet<Ipv4Addr>,
    accepts_https: bool,
    dns: HashSet<IpAddr>,
    routers: HashMap<u8, Ipv4Addr>,
    /// How many routers away the site is; it only answers pings.
    site_at: u8,
    no_pings: bool,
    has_iperf: bool,
    saved: Mutex<Vec<DiagnosticRun>>,
}

impl HostProbe for &'static Lab {
    type Session = &'static Lab;
    async fn open(&self, _: &ScanScope) -> (Self::Session, Vec<ProbeWarning>) {
        let warning = ProbeWarning { message: "no".into(), remediation: Some("allow it".into()) };
        (self, if self.no_pings { vec![warning] } else { vec![] })
    }
}

impl ProbeSession for &'static Lab {
    async fn ping(&self, ip: Ipv4Addr, _: Duration) -> Option<Duration> {
        self.online.contains(&ip).then(|| Duration::from_millis(2))
    }
    async fn solicit(&self, _: Ipv4Addr) -> Option<String> {
        None
    }
    async fn neighbors(&self) -> Vec<Neighbor> {
        vec![]
    }
}

impl PathProbe for &'static Lab {
    async fn hop(&self, _: Ipv4Addr, _: Ipv4Addr, ttl: u8, _: Duration) -> Option<HopReply> {
        let from = *self.routers.get(&ttl)?;
        Some(HopReply { from, reached_target: false, rtt: Duration::from_millis(ttl.into()) })
    }
    async fn reaches(&self, _: Ipv4Addr, _: Ipv4Addr, ttl: u8, _: Duration) -> Option<Duration> {
        (self.site_at > 0 && ttl >= self.site_at).then(|| Duration::from_millis(9))
    }
    async fn pppoe_router(&self, _: Ipv4Addr, _: Ipv4Addr, _: Duration) -> Option<Ipv4Addr> {
        None
    }
    async fn lldp(&self, _: &NetworkInterface) -> Reading<Vec<RemoteDevice>> {
        Reading::Found(vec![])
    }
}

impl NetworkTester for &'static Lab {
    async fn addresses(&self, name: &str) -> Result<Vec<IpAddr>, String> {
        match name {
            "site.example" => Ok(vec!["2001:db8::1".parse().unwrap(), SITE.into()]),
            "six.example" => Ok(vec!["2001:db8::1".parse().unwrap()]),
            _ => Err("unknown".into()),
        }
    }
    async fn ask_dns(&self, server: IpAddr, _: &str, _: Duration) -> DnsAnswer {
        if self.dns.contains(&server) {
            DnsAnswer { time: Some(Duration::from_millis(4)), addresses: Ok(vec![SITE.to_string()]) }
        } else {
            DnsAnswer { time: None, addresses: Err("No answer".into()) }
        }
    }
    async fn hostname(&self, _: &NetworkInterface, ip: Ipv4Addr) -> Option<String> {
        (ip == GATEWAY).then(|| "router.example".into())
    }
    async fn connects(&self, _: Ipv4Addr, _: u16, _: Duration) -> bool {
        self.accepts_https
    }
    async fn speed(&self, _: &SpeedSource, report: &(impl Fn(SpeedResult) + Send + Sync)) -> AppResult<()> {
        report(SpeedResult {
            phase: SpeedPhase::Downloading,
            provider: "Lab".into(),
            server: None,
            location: None,
            download_bps: Some(1),
            upload_bps: None,
            downloaded_bytes: 1,
            uploaded_bytes: 0,
            min_rtt_us: None,
        });
        std::future::pending().await
    }
}

impl LanSpeedMeter for &'static Lab {
    async fn version(&self) -> Option<String> {
        self.has_iperf.then(|| "iperf 3".into())
    }
    async fn measure(&self, _: Ipv4Addr, _: u16, _: u32, is_download: bool) -> AppResult<LanDirection> {
        Ok(LanDirection { bps: if is_download { 200 } else { 100 }, bytes: 1, retransmits: None })
    }
}

impl DiagnosticRepository for &'static Lab {
    async fn save(&self, run: &DiagnosticRun) -> AppResult<i64> {
        self.saved.lock().unwrap().push(run.clone());
        Ok(1)
    }
    async fn runs(&self) -> AppResult<Vec<DiagnosticRun>> {
        Ok(vec![])
    }
}

fn surroundings() -> Surroundings {
    let interface = NetworkInterface {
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
        dns_servers: vec![OWN_DNS],
        dhcp: DhcpStatus::Unknown,
        mtu: None,
        wifi: None,
    };
    Surroundings { interface: Some(interface), local_devices: vec![GATEWAY, PRINTER] }
}

type Service = Arc<DiagnosticService<&'static Lab, &'static Lab, &'static Lab, &'static Lab, &'static Lab>>;

fn service(lab: Lab) -> (Service, &'static Lab) {
    let lab: &'static Lab = Box::leak(Box::new(lab));
    (Arc::new(DiagnosticService::new(lab, lab, lab, lab, lab, |_| ())), lab)
}

async fn run_in(lab: Lab, surroundings: Surroundings, request: DiagnosticRequest) -> DiagnosticRun {
    let (service, lab) = service(lab);
    service.start(surroundings, request).unwrap();
    while service.state().unwrap().status == RunStatus::Running {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let run = service.state().unwrap();
    assert_eq!(lab.saved.lock().unwrap().len(), 1);
    run
}

async fn run(lab: Lab, request: DiagnosticRequest) -> DiagnosticRun {
    run_in(lab, surroundings(), request).await
}

async fn check(lab: Lab) -> CheckResult {
    let Some(DiagnosticResult::Check(result)) = run(lab, DiagnosticRequest::Check).await.result else {
        panic!()
    };
    result
}

fn ping(target: &str) -> DiagnosticRequest {
    DiagnosticRequest::Ping { target: target.into(), count: 3, interval_ms: 1000 }
}

#[tokio::test(start_paused = true)]
async fn the_check_names_the_broken_part() {
    let all_dns = || HashSet::from([OWN_DNS, OTHER_DNS]);
    let online = |ips: &[Ipv4Addr]| ips.iter().copied().collect::<HashSet<_>>();
    let healthy = check(Lab { online: online(&[GATEWAY, INTERNET]), dns: all_dns(), ..Lab::default() }).await;
    assert_eq!(healthy.verdict, Some(Verdict::Healthy));
    assert_eq!(healthy.internet.unwrap().received, 10);

    for (lab, expected) in [
        (Lab { online: online(&[INTERNET]), dns: all_dns(), ..Lab::default() }, Verdict::GatewayIgnoresPing),
        (Lab { online: online(&[GATEWAY]), ..Lab::default() }, Verdict::Internet),
        (Lab { online: online(&[PRINTER]), ..Lab::default() }, Verdict::Gateway),
        (Lab::default(), Verdict::LocalNetwork),
        (
            Lab { online: online(&[GATEWAY, INTERNET]), dns: HashSet::from([OTHER_DNS]), ..Lab::default() },
            Verdict::DnsServer,
        ),
        (Lab { online: online(&[GATEWAY, INTERNET]), ..Lab::default() }, Verdict::DnsBlocked),
        // Pings are blocked, but the Internet works.
        (
            Lab { online: online(&[GATEWAY]), accepts_https: true, dns: all_dns(), ..Lab::default() },
            Verdict::Healthy,
        ),
    ] {
        assert_eq!(check(lab).await.verdict, Some(expected));
    }
}

#[tokio::test(start_paused = true)]
async fn the_check_also_works_without_a_connection() {
    let run = run_in(Lab::default(), Surroundings::default(), DiagnosticRequest::Check).await;
    let Some(DiagnosticResult::Check(result)) = run.result else { panic!() };
    assert_eq!((result.verdict, result.steps.len()), (Some(Verdict::ThisComputer), 1));
    let (service, _) = service(Lab::default());
    assert!(service.start(Surroundings::default(), ping("192.0.2.1")).is_err());
}

#[tokio::test(start_paused = true)]
async fn pings_a_name_at_the_chosen_pace() {
    let started = Instant::now();
    let run = run(Lab { online: HashSet::from([SITE]), ..Lab::default() }, ping(" Site.Example. ")).await;
    let Some(DiagnosticResult::Ping(PingResult { address, summary, .. })) = run.result else { panic!() };
    assert_eq!((address, summary.sent, summary.avg_us), (SITE, 3, Some(2000)));
    assert!(started.elapsed() >= Duration::from_secs(2));
}

#[tokio::test(start_paused = true)]
async fn a_forbidden_ping_is_not_packet_loss() {
    let run = run(Lab { no_pings: true, ..Lab::default() }, ping("192.0.2.1")).await;
    assert_eq!((run.status, run.result), (RunStatus::Failed, None));
    assert_eq!(run.error.unwrap().remediation.as_deref(), Some("allow it"));
}

#[tokio::test(start_paused = true)]
async fn traceroute_shows_silent_hops_and_finds_a_quiet_target() {
    let routers = HashMap::from([(1, GATEWAY), (3, Ipv4Addr::new(198, 51, 100, 1))]);
    let request = DiagnosticRequest::Traceroute { target: "site.example".into() };
    let found = run(Lab { routers: routers.clone(), site_at: 4, ..Lab::default() }, request.clone()).await;
    let Some(DiagnosticResult::Traceroute(TraceResult { hops, reached, .. })) = found.result else {
        panic!()
    };
    assert!(reached);
    assert_eq!(hops.iter().map(|hop| hop.routers.len()).collect::<Vec<_>>(), [1, 0, 1, 1]);
    assert_eq!(hops[0].routers[0].hostname.as_deref(), Some("router.example"));
    assert_eq!((hops[1].times_us.as_slice(), hops[3].routers[0].ip), (&[None; 3][..], SITE));

    let lost = run(Lab { routers, ..Lab::default() }, request).await;
    let Some(DiagnosticResult::Traceroute(TraceResult { hops, reached, .. })) = lost.result else { panic!() };
    assert_eq!((hops.len(), reached), (11, false));
}

#[tokio::test(start_paused = true)]
async fn dns_compares_the_own_server_with_a_public_one() {
    let lab = Lab { dns: HashSet::from([OTHER_DNS]), ..Lab::default() };
    let run = run(lab, DiagnosticRequest::Dns { name: "site.example".into() }).await;
    let Some(DiagnosticResult::Dns(result)) = run.result else { panic!() };
    let [own, other] = &result.servers[..] else { panic!() };
    assert_eq!((own.server, own.is_comparison, own.times_us.as_slice()), (OWN_DNS, false, &[None; 3][..]));
    assert!(own.problem.is_some() && other.is_comparison && other.problem.is_none());
}

#[tokio::test(start_paused = true)]
async fn a_test_can_be_stopped_and_blocks_others_until_then() {
    let (service, lab) = service(Lab::default());
    let source = SpeedSource::MLab { accepts_publication: true };
    service.start(surroundings(), DiagnosticRequest::InternetSpeed { source }).unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(service.start(surroundings(), DiagnosticRequest::Check).is_err());
    service.cancel();
    tokio::time::sleep(Duration::from_millis(1)).await;
    let run = service.state().unwrap();
    assert_eq!(run.status, RunStatus::Cancelled);
    assert!(run.result.is_some(), "keeps what was measured");
    assert_eq!(lab.saved.lock().unwrap().len(), 1);
    assert!(service.start(surroundings(), DiagnosticRequest::Check).is_ok());
}

#[tokio::test(start_paused = true)]
async fn lan_speed_stays_in_the_local_network() {
    let request =
        |target: &str| DiagnosticRequest::LanSpeed { target: target.into(), port: 5201, seconds: 5 };
    let public = run(Lab { has_iperf: true, ..Lab::default() }, request("203.0.113.5")).await;
    assert_eq!(public.status, RunStatus::Failed);
    let missing = run(Lab::default(), request("10.0.0.2")).await;
    assert!(missing.error.unwrap().message.contains("not installed"));
    let done = run(Lab { has_iperf: true, ..Lab::default() }, request("10.0.0.2")).await;
    let Some(DiagnosticResult::LanSpeed(result)) = done.result else { panic!() };
    assert_eq!((result.upload.unwrap().bps, result.download.unwrap().bps), (100, 200));
}

#[test]
fn refuses_what_cannot_be_tested() {
    for target in ["", "-c", "a b", "a;b", "127.0.0.1", "224.0.0.1", "255.255.255.255", "0.0.0.0", "a/b"] {
        assert!(checked(ping(target)).is_err(), "{target}");
    }
    for (count, interval_ms) in [(0, 1000), (1001, 1000), (5, 199)] {
        let request = DiagnosticRequest::Ping { target: "a.example".into(), count, interval_ms };
        assert!(checked(request).is_err());
    }
    let speed = |source| checked(DiagnosticRequest::InternetSpeed { source });
    assert!(speed(SpeedSource::MLab { accepts_publication: false }).is_err());
    for url in ["file:///etc/passwd", "https://", "example.com"] {
        assert!(speed(SpeedSource::Own { url: url.into() }).is_err(), "{url}");
    }
    assert!(checked(DiagnosticRequest::Dns { name: "192.0.2.1".into() }).is_err());
}

#[tokio::test]
async fn says_when_a_name_has_no_usable_address() {
    let (service, _) = service(Lab::default());
    assert!(service.resolve("six.example").await.unwrap_err().message.contains("IPv6"));
    assert!(service.resolve("gone.example").await.unwrap_err().message.contains("unknown"));
}
