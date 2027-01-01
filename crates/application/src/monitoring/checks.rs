//! One round of checks.

use std::{
    net::{IpAddr, Ipv4Addr},
    time::Duration,
};

use futures_util::future::join_all;
use netscope_domain::{
    monitoring::{MOST_DEVICES, MonitorEvent, MonitoringSettings, TargetKind},
    network::{LinkStatus, NetworkInterface},
};
use tokio::time::Instant;

use super::{MonitorService, Run, Session, now_ms};
use crate::{
    diagnostics::scope_of,
    ports::{
        HostProbe, Metric, MonitorContext, MonitorRepository, NetworkIdentity, NetworkTester, NewSample,
        ProbeSession, ScanScope, TrafficMeter,
    },
};

const INTERNET: [Ipv4Addr; 2] = [Ipv4Addr::new(1, 1, 1, 1), Ipv4Addr::new(8, 8, 8, 8)];
const HTTPS: u16 = 443;
/// Reserved for examples (RFC 2606), and always present.
const KNOWN_NAME: &str = "example.com";
const TIMEOUT: Duration = Duration::from_secs(1);
const MAC_WAIT: Duration = Duration::from_millis(300);

type Wanted = (TargetKind, Option<i64>, String);

pub(super) fn usable_scope(interface: &NetworkInterface) -> Option<ScanScope> {
    if interface.status != LinkStatus::Up {
        return None;
    }
    scope_of(interface).filter(|scope| !scope.source.is_link_local())
}

fn gateway_of(scope: &ScanScope) -> Option<Ipv4Addr> {
    scope.interface.gateways.iter().find_map(|gateway| match gateway {
        IpAddr::V4(ip) => Some(*ip),
        IpAddr::V6(_) => None,
    })
}

pub(crate) fn identity_of(scope: &ScanScope, gateway_mac: Option<String>) -> NetworkIdentity {
    let cidr = scope
        .interface
        .ipv4
        .iter()
        .find(|address| address.address == IpAddr::V4(scope.source))
        .map(|address| address.network.clone())
        .unwrap_or_default();
    NetworkIdentity {
        interface_id: scope.interface.id.clone(),
        cidr,
        label: scope.interface.wifi.as_ref().and_then(|wifi| wifi.ssid.clone()),
        gateway_ip: gateway_of(scope),
        gateway_mac,
    }
}

pub(crate) async fn gateway_mac(probe: &impl ProbeSession, scope: &ScanScope) -> Option<String> {
    let gateway = gateway_of(scope)?;
    if let Some(mac) = probe.solicit(gateway).await {
        return Some(mac);
    }
    tokio::time::sleep(MAC_WAIT).await;
    probe.neighbors().await.into_iter().find(|neighbor| neighbor.ip == gateway)?.mac
}

pub(super) fn wanted_targets(
    scope: &ScanScope,
    settings: &MonitoringSettings,
    devices: &[(i64, Ipv4Addr)],
) -> Vec<Wanted> {
    let gateway = gateway_of(scope);
    let mut wanted = vec![(TargetKind::Interface, None, scope.interface.name.clone())];
    wanted.extend(gateway.map(|ip| (TargetKind::Gateway, None, ip.to_string())));
    if settings.checks_internet {
        wanted.push((TargetKind::Internet, None, INTERNET[0].to_string()));
    }
    wanted.extend(scope.interface.dns_servers.first().map(|ip| (TargetKind::Dns, None, ip.to_string())));
    let others = devices.iter().filter(|(_, ip)| Some(*ip) != gateway && *ip != scope.source);
    wanted.extend(others.take(MOST_DEVICES).map(|(id, ip)| (TargetKind::Device, Some(*id), ip.to_string())));
    wanted
}

/// `time_us` is the first try; the others only make sure that one lost packet is no outage.
#[derive(Clone, Copy)]
struct Answer {
    time_us: Option<u32>,
    is_reachable: bool,
}

fn micros(time: Duration) -> u32 {
    u32::try_from(time.as_micros()).unwrap_or(u32::MAX)
}

impl<C, H, N, T, R> MonitorService<C, H, N, T, R>
where
    C: MonitorContext,
    H: HostProbe,
    N: NetworkTester,
    T: TrafficMeter,
    R: MonitorRepository,
{
    pub(super) fn check_interface(
        &self,
        run: &mut Run<H::Session>,
        scope: Option<&ScanScope>,
        at: i64,
        samples: &mut Vec<NewSample>,
        events: &mut Vec<MonitorEvent>,
    ) {
        let Some(target) = run.targets.iter_mut().find(|target| target.kind == TargetKind::Interface) else {
            return;
        };
        events.extend(target.apply(scope.is_some(), at));
        let counters = scope.and_then(|scope| {
            Some((scope.interface.id.clone(), self.traffic.counters(&scope.interface)?, Instant::now()))
        });
        if let (Some((id, now, now_at)), Some((old_id, old, old_at))) = (&counters, &run.counters)
            && id == old_id
        {
            let seconds = now_at.duration_since(*old_at).as_secs_f64();
            // Counters start again at zero when a driver is reloaded.
            let pairs = [(Metric::Received, now.received, old.received), (Metric::Sent, now.sent, old.sent)];
            for (metric, now, old) in pairs {
                if let Some(bytes) = now.checked_sub(old)
                    && seconds > 0.0
                {
                    let value = Some(bytes as f64 * 8.0 / seconds);
                    samples.push(NewSample { target_id: target.id, metric, value });
                }
            }
        }
        run.counters = counters;
    }

    pub(super) async fn check_targets(
        &self,
        run: &mut Run<H::Session>,
        at: i64,
        samples: &mut Vec<NewSample>,
        events: &mut Vec<MonitorEvent>,
    ) {
        let Some(session) = &run.session else { return };
        let checks = run.targets.iter().map(|target| self.check_one(session, target.kind, &target.address));
        let answers = join_all(checks).await;
        let internet_works = run.targets.iter().zip(&answers).any(|(target, answer)| {
            target.kind == TargetKind::Internet && answer.is_some_and(|answer| answer.is_reachable)
        });
        // Long timeouts belong to the moment of the answer, not of the question.
        let now = now_ms().max(at);
        for (target, answer) in run.targets.iter_mut().zip(answers) {
            let Some(mut answer) = answer else { continue };
            // Many routers pass on traffic without answering pings themselves.
            answer.is_reachable |= target.kind == TargetKind::Gateway && internet_works;
            // A target that never answers pings but works has no response time, and no packet loss.
            if answer.time_us.is_some() || target.has_answered || !answer.is_reachable {
                target.push(answer.time_us);
                let metric = if target.kind == TargetKind::Dns { Metric::Dns } else { Metric::Latency };
                let value = answer.time_us.map(f64::from);
                samples.push(NewSample { target_id: target.id, metric, value });
            }
            events.extend(target.apply(answer.is_reachable, if answer.is_reachable { now } else { at }));
        }
    }

    /// `None` when it cannot be checked.
    async fn check_one(
        &self,
        session: &Session<H::Session>,
        kind: TargetKind,
        address: &str,
    ) -> Option<Answer> {
        let ip: IpAddr = address.parse().ok()?;
        if kind == TargetKind::Dns {
            return Some(self.check_dns(&session.scope.interface.dns_servers, ip).await);
        }
        let IpAddr::V4(ip) = ip else { return None };
        let probe = &session.probe;
        let can_ping = session.ping_problem.is_none();
        if can_ping && let Some(time) = probe.ping(ip, TIMEOUT).await {
            return Some(Answer { time_us: Some(micros(time)), is_reachable: true });
        }
        let is_reachable = if kind == TargetKind::Internet {
            let (first, second, web, other_web) = tokio::join!(
                probe.ping(INTERNET[0], TIMEOUT),
                probe.ping(INTERNET[1], TIMEOUT),
                self.network.connects(INTERNET[0], HTTPS, TIMEOUT),
                self.network.connects(INTERNET[1], HTTPS, TIMEOUT),
            );
            first.is_some() || second.is_some() || web || other_web
        } else if can_ping {
            let (first, second) = tokio::join!(probe.ping(ip, TIMEOUT), probe.ping(ip, TIMEOUT));
            first.is_some() || second.is_some()
        } else {
            return None;
        };
        Some(Answer { time_us: None, is_reachable })
    }

    async fn check_dns(&self, servers: &[IpAddr], first: IpAddr) -> Answer {
        let answer = self.network.ask_dns(first, KNOWN_NAME, TIMEOUT).await;
        if answer.addresses.is_ok() {
            return Answer { time_us: answer.time.map(micros), is_reachable: true };
        }
        let again = servers.iter().take(3).map(|server| self.network.ask_dns(*server, KNOWN_NAME, TIMEOUT));
        let is_reachable = join_all(again).await.iter().any(|answer| answer.addresses.is_ok());
        Answer { time_us: None, is_reachable }
    }
}
