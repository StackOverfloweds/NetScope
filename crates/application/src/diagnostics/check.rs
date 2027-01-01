//! Finds out which part of the connection is broken.

use std::{
    net::{IpAddr, Ipv4Addr},
    time::Duration,
};

use netscope_domain::{
    diagnostics::{
        CheckResult, CheckStep, CheckStepKind, DiagnosticResult, Findings, PingSummary, StepOutcome, locate,
    },
    network::LinkStatus,
};

use super::{
    DiagnosticService, Surroundings,
    measure::{DNS_TIMEOUT, OTHER_DNS},
    scope_of,
};
use crate::{
    AppResult,
    ports::{
        DiagnosticRepository, HostProbe, LanSpeedMeter, NetworkTester, PathProbe, ProbeSession, ScanScope,
    },
};

const INTERNET: [Ipv4Addr; 2] = [Ipv4Addr::new(1, 1, 1, 1), Ipv4Addr::new(8, 8, 8, 8)];
const HTTPS: u16 = 443;
/// Reserved for examples (RFC 2606), and always present.
const KNOWN_NAME: &str = "example.com";
const GATEWAY_PINGS: u32 = 5;
const INTERNET_PINGS: u32 = 10;
const INTERVAL: Duration = Duration::from_millis(200);
const MOST_LOCAL_DEVICES: usize = 5;
const TIMEOUT: Duration = Duration::from_secs(1);

impl<H, P, N, L, R> DiagnosticService<H, P, N, L, R>
where
    H: HostProbe,
    P: PathProbe,
    N: NetworkTester,
    L: LanSpeedMeter,
    R: DiagnosticRepository,
{
    pub(super) async fn check(&self, surroundings: &Surroundings) -> AppResult<()> {
        let mut result = CheckResult::default();
        let mut found = Findings::default();

        let connected =
            surroundings.interface.as_ref().filter(|interface| interface.status == LinkStatus::Up);
        let scope = connected.and_then(scope_of).filter(|scope| !scope.source.is_link_local());
        found.interface = passed(scope.is_some());
        let detail = match (&scope, &surroundings.interface) {
            (Some(scope), _) => format!("{} has the address {}", scope.interface.name, scope.source),
            (None, Some(interface)) => format!("{} has no usable address", interface.name),
            (None, None) => "No cable or WiFi is connected".into(),
        };
        self.step(&mut result, CheckStepKind::Interface, found.interface, detail);
        if let Some(scope) = scope {
            self.check_network(&scope, &surroundings.local_devices, &mut result, &mut found).await?;
        }
        result.verdict = Some(locate(found));
        self.report(DiagnosticResult::Check(result));
        Ok(())
    }

    async fn check_network(
        &self,
        scope: &ScanScope,
        local_devices: &[Ipv4Addr],
        result: &mut CheckResult,
        found: &mut Findings,
    ) -> AppResult<()> {
        let session = self.open(scope).await?;
        let gateway = scope.interface.gateways.iter().find_map(|gateway| match gateway {
            IpAddr::V4(ip) => Some(*ip),
            IpAddr::V6(_) => None,
        });
        let detail = match gateway {
            Some(ip) => {
                let summary =
                    PingSummary::of(&self.pings(&session, ip, GATEWAY_PINGS, INTERVAL, |_| ()).await);
                found.gateway = passed(summary.received > 0);
                let detail = answered(ip, &summary);
                result.gateway = Some(summary);
                detail
            }
            None => "This network has no gateway".into(),
        };
        self.step(result, CheckStepKind::Gateway, found.gateway, detail);

        let (reachable, detail) = self.check_internet(&session, result).await;
        found.internet = passed(reachable);
        self.step(result, CheckStepKind::Internet, found.internet, detail);

        if !reachable {
            if found.gateway != StepOutcome::Passed {
                let detail = self.check_local_devices(&session, gateway, local_devices, found).await;
                self.step(result, CheckStepKind::LocalDevice, found.local_device, detail);
            }
            return Ok(());
        }

        let own: Vec<IpAddr> = scope.interface.dns_servers.clone();
        let detail;
        (found.dns, detail) = self.check_dns(&own).await;
        self.step(result, CheckStepKind::Dns, found.dns, detail);
        if found.dns == StepOutcome::Failed {
            let detail;
            (found.other_dns, detail) = self.check_dns(&[OTHER_DNS]).await;
            self.step(result, CheckStepKind::OtherDns, found.other_dns, detail);
        }
        Ok(())
    }

    async fn check_internet(&self, session: &H::Session, result: &mut CheckResult) -> (bool, String) {
        for ip in INTERNET {
            // One lost packet does not mean that the Internet is gone.
            if session.ping(ip, TIMEOUT).await.is_none() && session.ping(ip, TIMEOUT).await.is_none() {
                continue;
            }
            let summary = PingSummary::of(&self.pings(session, ip, INTERNET_PINGS, INTERVAL, |_| ()).await);
            let detail = answered(ip, &summary);
            result.internet = Some(summary);
            return (true, detail);
        }
        // Some networks block pings to the Internet.
        for ip in INTERNET {
            if self.network.connects(ip, HTTPS, TIMEOUT * 2).await {
                return (true, format!("{ip} accepts connections, but pings are blocked"));
            }
        }
        (false, format!("{} and {} do not answer", INTERNET[0], INTERNET[1]))
    }

    async fn check_local_devices(
        &self,
        session: &H::Session,
        gateway: Option<Ipv4Addr>,
        devices: &[Ipv4Addr],
        found: &mut Findings,
    ) -> String {
        let others: Vec<Ipv4Addr> =
            devices.iter().copied().filter(|ip| Some(*ip) != gateway).take(MOST_LOCAL_DEVICES).collect();
        if others.is_empty() {
            return "No other device is known. Scan the network once to allow this step".into();
        }
        for ip in &others {
            if session.ping(*ip, TIMEOUT).await.is_some() {
                found.local_device = StepOutcome::Passed;
                return format!("{ip} answers");
            }
        }
        found.local_device = StepOutcome::Failed;
        format!("None of {} known devices answers", others.len())
    }

    async fn check_dns(&self, servers: &[IpAddr]) -> (StepOutcome, String) {
        if servers.is_empty() {
            // The servers are unknown, but the system can still be asked.
            return match self.network.addresses(KNOWN_NAME).await {
                Ok(_) => (StepOutcome::Passed, format!("The system finds {KNOWN_NAME}")),
                Err(problem) => {
                    (StepOutcome::Failed, format!("The system does not find {KNOWN_NAME}: {problem}"))
                }
            };
        }
        let mut problems = vec![];
        for server in servers {
            for _ in 0..2 {
                match self.network.ask_dns(*server, KNOWN_NAME, DNS_TIMEOUT).await.addresses {
                    Ok(_) => return (StepOutcome::Passed, format!("{server} finds {KNOWN_NAME}")),
                    Err(problem) => problems.push(format!("{server}: {problem}")),
                }
            }
        }
        problems.dedup();
        (StepOutcome::Failed, problems.join(". "))
    }

    fn step(&self, result: &mut CheckResult, kind: CheckStepKind, outcome: StepOutcome, detail: String) {
        result.steps.push(CheckStep { kind, outcome, detail });
        self.report(DiagnosticResult::Check(result.clone()));
    }
}

fn passed(is_passed: bool) -> StepOutcome {
    if is_passed { StepOutcome::Passed } else { StepOutcome::Failed }
}

fn answered(ip: Ipv4Addr, summary: &PingSummary) -> String {
    format!("{ip} answered {} of {} pings", summary.received, summary.sent)
}
