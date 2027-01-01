//! The scan itself: find hosts, then ask them for details. Knows nothing about storage or UI.

use std::{collections::BTreeMap, net::Ipv4Addr, pin::pin, time::Duration};

use futures_util::{StreamExt, stream};
use netscope_domain::{
    device::{HostObservation, HostnameSource, SeenBy, ServiceSource, is_randomized_mac},
    fingerprint::{classify, operating_system},
    scan::{DiscoveryMethod, ScanConfig, ScanTarget},
};
use serde::{Deserialize, Serialize};
use specta::Type;
use tokio::{
    sync::Mutex,
    time::{Instant, Interval, MissedTickBehavior, interval, sleep},
};
use tokio_util::sync::CancellationToken;

use crate::ports::{Announcement, HostInspector, NeighborState, ProbeSession, ScanScope};

const NEIGHBOR_POLL: Duration = Duration::from_millis(500);
/// Linux re-checks a stale neighbor after 5 s, then asks up to 3 times, 1 s apart.
const NEIGHBOR_SETTLE: Duration = Duration::from_secs(9);
/// Linux trusts a neighbor for up to 45 s (1.5 times the default `base_reachable_time`) without asking.
const NEIGHBOR_TRUST: Duration = Duration::from_secs(45);
const LISTEN: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ScanPhase {
    FindingHosts,
    /// Waits until the OS has checked devices again that it only remembers.
    Confirming,
    Identifying,
    ScanningPorts,
    Saving,
}

pub struct Plan {
    pub scope: ScanScope,
    pub target: ScanTarget,
    pub config: ScanConfig,
    pub gateway: Option<Ipv4Addr>,
}

pub struct Findings {
    pub hosts: BTreeMap<Ipv4Addr, HostObservation>,
    pub probed: u32,
    pub cancelled: bool,
}

/// Called whenever something changed. Must return quickly.
pub trait Report: Fn(ScanPhase, u32, &BTreeMap<Ipv4Addr, HostObservation>) + Send + Sync {}
impl<F: Fn(ScanPhase, u32, &BTreeMap<Ipv4Addr, HostObservation>) + Send + Sync> Report for F {}

/// Spreads probes evenly instead of sending bursts.
struct RateLimit(Mutex<Interval>);

impl RateLimit {
    fn per_second(limit: u16) -> Self {
        let mut interval = interval(Duration::from_secs(1) / u32::from(limit.max(1)));
        interval.set_missed_tick_behavior(MissedTickBehavior::Delay);
        Self(Mutex::new(interval))
    }

    async fn wait(&self) {
        self.0.lock().await.tick().await;
    }
}

pub async fn run<S: ProbeSession, I: HostInspector>(
    plan: &Plan,
    session: &S,
    inspector: &I,
    cancel: &CancellationToken,
    report: &impl Report,
) -> Findings {
    let mut findings = Findings { hosts: BTreeMap::new(), probed: 0, cancelled: false };
    let completed = cancel.run_until_cancelled(steps(plan, session, inspector, &mut findings, report)).await;
    findings.cancelled = completed.is_none();
    // Whatever was found before a cancellation is still worth describing.
    for host in findings.hosts.values_mut() {
        describe(host, plan, inspector);
    }
    findings
}

async fn steps<S: ProbeSession, I: HostInspector>(
    plan: &Plan,
    session: &S,
    inspector: &I,
    findings: &mut Findings,
    report: &impl Report,
) {
    let limit = RateLimit::per_second(plan.config.rate_limit_pps);
    add_this_computer(plan, inspector, findings);
    report(ScanPhase::FindingHosts, 0, &findings.hosts);

    let listen = async {
        let announcements = async |method, source: ServiceSource| match (plan.config.has(method), source) {
            (false, _) => vec![],
            (true, ServiceSource::Mdns) => inspector.mdns(&plan.scope, LISTEN).await,
            (true, ServiceSource::Ssdp) => inspector.ssdp(&plan.scope, LISTEN).await,
        };
        tokio::join!(
            announcements(DiscoveryMethod::Mdns, ServiceSource::Mdns),
            announcements(DiscoveryMethod::Ssdp, ServiceSource::Ssdp),
        )
    };
    let (_, (mdns, ssdp)) = tokio::join!(find_hosts(plan, session, &limit, findings, report), listen);
    for announcement in mdns.into_iter().chain(ssdp) {
        merge_announcement(plan, findings, announcement);
    }
    for host in findings.hosts.values_mut() {
        describe(host, plan, inspector);
    }

    report(ScanPhase::Identifying, findings.probed, &findings.hosts);
    if plan.config.has(DiscoveryMethod::Hostname) {
        resolve_names(plan, inspector, &limit, findings).await;
        report(ScanPhase::Identifying, findings.probed, &findings.hosts);
    }
    if plan.config.has(DiscoveryMethod::TcpPorts) {
        scan_ports(plan, inspector, &limit, findings, report).await;
    }
}

fn add_this_computer(plan: &Plan, inspector: &impl HostInspector, findings: &mut Findings) {
    if !plan.target.contains(plan.scope.source) {
        return;
    }
    let mut host = HostObservation::new(plan.scope.source);
    host.seen_by.insert(SeenBy::ThisComputer);
    host.mac = plan.scope.interface.mac.clone();
    host.name_if_missing(inspector.own_hostname(), HostnameSource::ThisComputer);
    findings.hosts.insert(host.ip, host);
}

async fn find_hosts<S: ProbeSession>(
    plan: &Plan,
    session: &S,
    limit: &RateLimit,
    findings: &mut Findings,
    report: &impl Report,
) {
    let started = Instant::now();
    let use_arp = plan.config.has(DiscoveryMethod::Arp) && plan.scope.is_on_link;
    let timeout = Duration::from_millis(plan.config.timeout_ms.into());
    let probe = |ip: Ipv4Addr| async move {
        let mut mac = None;
        if use_arp {
            limit.wait().await;
            mac = session.solicit(ip).await;
        }
        let mut rtt = None;
        if plan.config.has(DiscoveryMethod::Icmp) {
            for _ in 0..=plan.config.retry_count {
                limit.wait().await;
                rtt = session.ping(ip, timeout).await;
                if rtt.is_some() {
                    break;
                }
            }
        }
        (ip, mac, rtt)
    };
    let targets = plan.target.hosts().filter(|ip| *ip != plan.scope.source);
    let mut probes =
        pin!(stream::iter(targets.map(probe)).buffer_unordered(plan.config.concurrency.max(1).into()));

    // Neighbor entries of silent hosts expire, so they are collected while probing, not only at the end.
    let mut poll = interval(NEIGHBOR_POLL);
    poll.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            result = probes.next() => {
                let Some((ip, mac, rtt)) = result else { break };
                findings.probed += 1;
                if let Some(mac) = mac {
                    see(findings, ip, SeenBy::Arp).mac = Some(mac);
                }
                if let Some(rtt) = rtt {
                    see(findings, ip, SeenBy::Icmp).rtt_us = Some(u32::try_from(rtt.as_micros()).unwrap_or(u32::MAX));
                }
            }
            _ = poll.tick(), if plan.scope.is_on_link => {
                collect_neighbors(plan, session, use_arp, findings).await;
            }
        }
        report(ScanPhase::FindingHosts, findings.probed, &findings.hosts);
    }
    if !plan.scope.is_on_link {
        return;
    }
    let mut deadline = Instant::now() + NEIGHBOR_SETTLE;
    loop {
        let open = collect_neighbors(plan, session, use_arp, findings).await;
        report(ScanPhase::Confirming, findings.probed, &findings.hosts);
        if !open.remembered.is_empty() && started.elapsed() < NEIGHBOR_TRUST {
            deadline = Instant::now() + NEIGHBOR_SETTLE;
        }
        let is_settled = !open.pending && open.remembered.is_empty();
        if is_settled || !use_arp || Instant::now() >= deadline {
            return;
        }
        // Traffic makes the OS check an entry again once it no longer trusts it.
        for ip in open.remembered {
            limit.wait().await;
            session.solicit(ip).await;
        }
        sleep(NEIGHBOR_POLL).await;
    }
}

/// Hosts that the OS cannot tell about yet.
#[derive(Default)]
struct Unsettled {
    pending: bool,
    remembered: Vec<Ipv4Addr>,
}

async fn collect_neighbors<S: ProbeSession>(
    plan: &Plan,
    session: &S,
    use_arp: bool,
    findings: &mut Findings,
) -> Unsettled {
    let mut open = Unsettled::default();
    for neighbor in session.neighbors().await {
        if !plan.target.contains(neighbor.ip) || neighbor.ip == plan.scope.source {
            continue;
        }
        match neighbor.state {
            NeighborState::Pending => open.pending |= !findings.hosts.contains_key(&neighbor.ip),
            NeighborState::Confirmed if use_arp => see(findings, neighbor.ip, SeenBy::Arp).mac = neighbor.mac,
            // The table still tells the MAC of hosts that answered in another way.
            NeighborState::Confirmed | NeighborState::Remembered => {
                match findings.hosts.get_mut(&neighbor.ip) {
                    Some(host) => host.mac = neighbor.mac,
                    None if neighbor.state == NeighborState::Remembered => open.remembered.push(neighbor.ip),
                    None => {}
                }
            }
        }
    }
    open
}

fn see(findings: &mut Findings, ip: Ipv4Addr, by: SeenBy) -> &mut HostObservation {
    let host = findings.hosts.entry(ip).or_insert_with(|| HostObservation::new(ip));
    host.seen_by.insert(by);
    host
}

fn merge_announcement(plan: &Plan, findings: &mut Findings, announcement: Announcement) {
    if !plan.target.contains(announcement.ip) {
        return;
    }
    let by = match announcement.service.source {
        ServiceSource::Mdns => SeenBy::Mdns,
        ServiceSource::Ssdp => SeenBy::Ssdp,
    };
    let host = see(findings, announcement.ip, by);
    host.services.insert(announcement.service);
    // DNS names are preferred; they replace this one in `resolve_names`.
    host.name_if_missing(announcement.hostname, HostnameSource::Mdns);
}

async fn resolve_names<I: HostInspector>(
    plan: &Plan,
    inspector: &I,
    limit: &RateLimit,
    findings: &mut Findings,
) {
    let lookup = |ip: Ipv4Addr| async move {
        limit.wait().await;
        let dns = inspector.dns_name(&plan.scope, ip).await;
        let netbios = if dns.is_none() {
            limit.wait().await;
            inspector.netbios_name(&plan.scope, ip).await
        } else {
            None
        };
        (ip, dns, netbios)
    };
    let ips: Vec<_> =
        findings.hosts.values().filter(|host| !host.is_this_computer()).map(|host| host.ip).collect();
    let mut lookups = pin!(stream::iter(ips.into_iter().map(lookup)).buffer_unordered(16));
    while let Some((ip, dns, netbios)) = lookups.next().await {
        let Some(host) = findings.hosts.get_mut(&ip) else { continue };
        if let Some(name) = dns {
            host.hostname = Some(name);
            host.hostname_source = Some(HostnameSource::Dns);
        }
        host.name_if_missing(netbios, HostnameSource::Netbios);
    }
}

async fn scan_ports<I: HostInspector>(
    plan: &Plan,
    inspector: &I,
    limit: &RateLimit,
    findings: &mut Findings,
    report: &impl Report,
) {
    report(ScanPhase::ScanningPorts, findings.probed, &findings.hosts);
    let timeout = Duration::from_millis(plan.config.timeout_ms.into());
    let ips: Vec<_> = findings.hosts.keys().copied().collect();
    let check = |(port, ip): (u16, Ipv4Addr)| async move {
        limit.wait().await;
        (ip, inspector.open_port(&plan.scope, ip, port, timeout).await)
    };
    // Port by port over all hosts, so a single device is never hit with everything at once.
    let pairs: Vec<_> = plan
        .config
        .ports
        .iter()
        .flat_map(|port| ips.iter().map(|ip| (*port, *ip)).collect::<Vec<_>>())
        .collect();
    let mut checks = pin!(
        stream::iter(pairs.into_iter().map(check)).buffer_unordered(plan.config.concurrency.max(1).into())
    );
    let mut open: BTreeMap<Ipv4Addr, Vec<_>> = ips.iter().map(|ip| (*ip, vec![])).collect();
    while let Some((ip, port)) = checks.next().await {
        open.entry(ip).or_default().extend(port);
    }
    // Stored only once complete: a cancelled port scan must not look like "no open ports".
    for (ip, mut ports) in open {
        if let Some(host) = findings.hosts.get_mut(&ip) {
            ports.sort_by_key(|port| port.port);
            if !ports.is_empty() {
                host.seen_by.insert(SeenBy::Tcp);
            }
            host.open_ports = Some(ports);
        }
    }
    report(ScanPhase::ScanningPorts, findings.probed, &findings.hosts);
}

fn describe(host: &mut HostObservation, plan: &Plan, inspector: &impl HostInspector) {
    host.vendor =
        host.mac.as_deref().filter(|mac| !is_randomized_mac(mac)).and_then(|mac| inspector.vendor(mac));
    let result = classify(host, plan.gateway == Some(host.ip));
    host.category = result.category;
    host.category_score = result.score;
    host.category_evidence = result.evidence;
    (host.os_name, host.os_evidence) = operating_system(host).unzip();
}
