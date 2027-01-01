//! Ping, traceroute, DNS and LAN speed.

use std::{
    net::{IpAddr, Ipv4Addr},
    time::Duration,
};

use futures_util::future::join_all;
use netscope_domain::diagnostics::{
    DiagnosticResult, DnsResult, DnsServerResult, HopRouter, LanResult, PingResult, PingSummary, TraceHop,
    TraceResult,
};
use tokio::time::{Instant, sleep_until};

use super::DiagnosticService;
use crate::{
    AppError, AppResult, ErrorCode,
    ports::{
        DiagnosticRepository, HopReply, HostProbe, LanSpeedMeter, NetworkTester, PathProbe, ProbeSession,
        ScanScope,
    },
};

const PING_TIMEOUT: Duration = Duration::from_secs(2);
const HOP_TIMEOUT: Duration = Duration::from_millis(1500);
const PACKETS_PER_HOP: usize = 3;
const MOST_HOPS: u8 = 30;
/// A target that does not answer would otherwise take all hops.
const MOST_SILENT_HOPS: usize = 8;
pub(super) const DNS_TIMEOUT: Duration = Duration::from_secs(2);
const DNS_QUESTIONS: usize = 3;
pub(super) const OTHER_DNS: IpAddr = IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1));

pub(super) fn micros(time: Duration) -> u32 {
    u32::try_from(time.as_micros()).unwrap_or(u32::MAX)
}

impl<H, P, N, L, R> DiagnosticService<H, P, N, L, R>
where
    H: HostProbe,
    P: PathProbe,
    N: NetworkTester,
    L: LanSpeedMeter,
    R: DiagnosticRepository,
{
    pub(super) async fn open(&self, scope: &ScanScope) -> AppResult<H::Session> {
        let (session, warnings) = self.hosts.open(scope).await;
        // Without this, every ping would look lost.
        match warnings.into_iter().next() {
            None => Ok(session),
            Some(warning) => Err(AppError {
                code: ErrorCode::DiagnosticFailed,
                message: "This computer does not allow pings".into(),
                remediation: warning.remediation,
            }),
        }
    }

    /// Sends pings at a steady pace. `report` gets all answers so far.
    pub(super) async fn pings(
        &self,
        session: &H::Session,
        ip: Ipv4Addr,
        count: u32,
        interval: Duration,
        report: impl Fn(&[Option<u32>]),
    ) -> Vec<Option<u32>> {
        let mut replies = vec![];
        let mut next = Instant::now();
        for _ in 0..count {
            sleep_until(next).await;
            next = Instant::now() + interval;
            replies.push(session.ping(ip, PING_TIMEOUT).await.map(micros));
            report(&replies);
        }
        replies
    }

    pub(super) async fn ping(
        &self,
        scope: &ScanScope,
        target: &str,
        planned: u32,
        interval_ms: u32,
    ) -> AppResult<()> {
        let address = self.resolve(target).await?;
        let session = self.open(scope).await?;
        let report = |replies: &[Option<u32>]| {
            self.report(DiagnosticResult::Ping(PingResult {
                address,
                planned,
                interval_ms,
                replies_us: replies.to_vec(),
                summary: PingSummary::of(replies),
            }));
        };
        self.pings(&session, address, planned, Duration::from_millis(interval_ms.into()), report).await;
        Ok(())
    }

    pub(super) async fn traceroute(&self, scope: &ScanScope, target: &str) -> AppResult<()> {
        let address = self.resolve(target).await?;
        let mut trace = TraceResult { address, hops: vec![], reached: false };
        for number in 1..=MOST_HOPS {
            let packets =
                (0..PACKETS_PER_HOP).map(|_| self.path.hop(scope.source, address, number, HOP_TIMEOUT));
            let mut replies: Vec<Option<HopReply>> = join_all(packets).await;
            if replies.iter().all(Option::is_none) {
                // Many targets ignore the packets that routers answer, but do answer a ping.
                let packets = (0..PACKETS_PER_HOP)
                    .map(|_| self.path.reaches(scope.source, address, number, HOP_TIMEOUT));
                replies = join_all(packets)
                    .await
                    .into_iter()
                    .map(|rtt| rtt.map(|rtt| HopReply { from: address, reached_target: true, rtt }))
                    .collect();
            }
            let mut ips: Vec<Ipv4Addr> = replies.iter().flatten().map(|reply| reply.from).collect();
            ips.sort_unstable();
            ips.dedup();
            let names = join_all(ips.iter().map(|ip| self.network.hostname(&scope.interface, *ip))).await;
            trace.reached = replies.iter().flatten().any(|reply| reply.reached_target);
            trace.hops.push(TraceHop {
                number,
                routers: ips
                    .into_iter()
                    .zip(names)
                    .map(|(ip, hostname)| HopRouter { ip, hostname })
                    .collect(),
                times_us: replies.iter().map(|reply| reply.as_ref().map(|reply| micros(reply.rtt))).collect(),
            });
            self.report(DiagnosticResult::Traceroute(trace.clone()));
            let silent = trace.hops.iter().rev().take_while(|hop| hop.routers.is_empty()).count();
            if trace.reached || silent >= MOST_SILENT_HOPS {
                break;
            }
        }
        Ok(())
    }

    pub(super) async fn dns(&self, scope: &ScanScope, name: &str) -> AppResult<()> {
        let mut servers: Vec<(IpAddr, bool)> = vec![];
        for server in &scope.interface.dns_servers {
            if !servers.contains(&(*server, false)) {
                servers.push((*server, false));
            }
        }
        if !servers.contains(&(OTHER_DNS, false)) {
            servers.push((OTHER_DNS, true));
        }
        let mut result = DnsResult { name: name.to_owned(), servers: vec![] };
        for (server, is_comparison) in servers {
            let mut entry =
                DnsServerResult { server, is_comparison, times_us: vec![], addresses: vec![], problem: None };
            for _ in 0..DNS_QUESTIONS {
                let answer = self.network.ask_dns(server, name, DNS_TIMEOUT).await;
                entry.times_us.push(answer.time.map(micros));
                match answer.addresses {
                    Ok(addresses) => (entry.addresses, entry.problem) = (addresses, None),
                    Err(problem) if entry.addresses.is_empty() => entry.problem = Some(problem),
                    Err(_) => {}
                }
            }
            result.servers.push(entry);
            self.report(DiagnosticResult::Dns(result.clone()));
        }
        Ok(())
    }

    pub(super) async fn lan_speed(&self, target: &str, port: u16, seconds: u32) -> AppResult<()> {
        let ip = self.resolve(target).await?;
        if !(ip.is_private() || ip.is_link_local()) {
            return Err(super::rejected(
                "This test is for devices in your own network, with a private address",
            ));
        }
        let Some(tool) = self.lan.version().await else {
            return Err(AppError::new(
                ErrorCode::DiagnosticFailed,
                "iperf3 is not installed on this computer",
            )
            .with_remediation("Install iperf3 here and on the other device, and run \"iperf3 -s\" there."));
        };
        let mut result = LanResult { tool, ..LanResult::default() };
        self.report(DiagnosticResult::LanSpeed(result.clone()));
        result.upload = Some(self.lan.measure(ip, port, seconds, false).await?);
        self.report(DiagnosticResult::LanSpeed(result.clone()));
        result.download = Some(self.lan.measure(ip, port, seconds, true).await?);
        self.report(DiagnosticResult::LanSpeed(result));
        Ok(())
    }
}
