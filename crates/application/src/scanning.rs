//! Starts, tracks, cancels and records scans. Only one runs at a time.

use std::{
    net::{IpAddr, Ipv4Addr},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use netscope_domain::{
    device::HostObservation,
    network::{InterfaceKind, LinkStatus, NetworkInterface, ProbeWarning},
    scan::{CUSTOM_PROFILE, DiscoveryMethod, ScanConfig, ScanRejection, ScanSession, ScanStatus, ScanTarget},
};
use serde::{Deserialize, Serialize};
use specta::Type;
use tokio::time::{Instant, sleep};
use tokio_util::sync::CancellationToken;

use crate::{
    AppError, AppResult, ErrorCode,
    discovery::{self, Plan, ScanPhase},
    ports::{
        HostInspector, HostProbe, NeighborState, NewScan, ProbeSession, ScanOutcome, ScanRepository,
        ScanScope,
    },
};

const REPORT_EVERY: Duration = Duration::from_millis(250);
const GATEWAY_ANSWER: Duration = Duration::from_millis(2000);

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ScanRequest {
    /// Range in CIDR notation; empty means the network of the interface.
    pub target: Option<String>,
    pub profile: String,
    /// Settings for the custom profile; ignored for the built-in ones.
    pub custom: Option<ScanConfig>,
    pub large_range_confirmed: bool,
}

/// The latest scan since the app started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ScanState {
    pub scan: ScanSession,
    pub phase: ScanPhase,
    pub hosts: Vec<HostObservation>,
    pub warnings: Vec<ProbeWarning>,
}

struct Current {
    state: ScanState,
    cancel: CancellationToken,
    reported_at: Option<Instant>,
}

enum Slot {
    Idle(Option<Current>),
    Starting,
    Running(Current),
}

pub struct ScanService<P, I, R> {
    probe: P,
    inspector: I,
    repository: R,
    slot: Mutex<Slot>,
    notify: Box<dyn Fn(&ScanState) + Send + Sync>,
}

impl<P: HostProbe, I: HostInspector, R: ScanRepository> ScanService<P, I, R> {
    pub fn new(
        probe: P,
        inspector: I,
        repository: R,
        notify: impl Fn(&ScanState) + Send + Sync + 'static,
    ) -> Self {
        Self { probe, inspector, repository, slot: Mutex::new(Slot::Idle(None)), notify: Box::new(notify) }
    }

    pub fn repository(&self) -> &R {
        &self.repository
    }

    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn state(&self) -> Option<ScanState> {
        match &*self.slot() {
            Slot::Running(current) | Slot::Idle(Some(current)) => Some(current.state.clone()),
            Slot::Starting | Slot::Idle(None) => None,
        }
    }

    pub fn cancel(&self) {
        if let Slot::Running(current) = &*self.slot() {
            current.cancel.cancel();
        }
    }

    /// Checks the request, records the scan, and continues in the background.
    pub async fn start(
        self: &Arc<Self>,
        interface: NetworkInterface,
        request: ScanRequest,
    ) -> AppResult<ScanState> {
        let previous = {
            let mut slot = self.slot();
            match std::mem::replace(&mut *slot, Slot::Starting) {
                Slot::Idle(previous) => previous,
                busy => {
                    *slot = busy;
                    return Err(rejected("A scan is already running"));
                }
            }
        };
        match self.prepare(interface, request).await {
            Ok((plan, session, state)) => {
                let cancel = CancellationToken::new();
                let current = Current { state: state.clone(), cancel: cancel.clone(), reported_at: None };
                *self.slot() = Slot::Running(current);
                (self.notify)(&state);
                let service = Arc::clone(self);
                tokio::spawn(async move { service.run(plan, session, cancel, state.scan.id).await });
                Ok(self.state().unwrap_or(state))
            }
            Err(error) => {
                *self.slot() = Slot::Idle(previous);
                Err(error)
            }
        }
    }

    async fn prepare(
        &self,
        interface: NetworkInterface,
        request: ScanRequest,
    ) -> AppResult<(Plan, P::Session, ScanState)> {
        let config = self.config(&request).await?;
        config.validate().map_err(refusal)?;
        let (plan, network_cidr) = plan(interface, &request, config)?;
        let (session, mut warnings) = self.probe.open(&plan.scope).await;
        if plan.config.has(DiscoveryMethod::Arp) && !plan.scope.is_on_link {
            if !plan.config.has(DiscoveryMethod::Icmp) {
                return Err(rejected("This range is behind a router, where ARP does not work. Turn on ping"));
            }
            warnings.push(ProbeWarning {
                message: "This range is behind a router: MAC addresses and vendors are not visible".into(),
                remediation: None,
            });
        }
        let gateway_mac = match plan.gateway {
            Some(gateway) => mac_of(&session, gateway).await,
            None => None,
        };
        let scan = self
            .repository
            .begin(NewScan {
                interface_id: plan.scope.interface.id.clone(),
                network_cidr,
                network_label: plan.scope.interface.wifi.as_ref().and_then(|wifi| wifi.ssid.clone()),
                gateway_ip: plan.gateway,
                gateway_mac,
                target: plan.target.range.to_string(),
                config: plan.config.clone(),
                hosts_total: u32::try_from(plan.target.hosts().filter(|ip| *ip != plan.scope.source).count())
                    .unwrap_or(u32::MAX),
            })
            .await?;
        Ok((plan, session, ScanState { scan, phase: ScanPhase::FindingHosts, hosts: vec![], warnings }))
    }

    async fn config(&self, request: &ScanRequest) -> AppResult<ScanConfig> {
        if request.profile == CUSTOM_PROFILE {
            let config = request.custom.clone().ok_or_else(|| rejected("The custom settings are missing"))?;
            config.validate().map_err(refusal)?;
            self.repository.save_custom_profile(&config).await?;
            return Ok(config);
        }
        netscope_domain::scan::ScanProfile::builtin()
            .into_iter()
            .find(|profile| profile.name == request.profile)
            .map(|profile| profile.config)
            .ok_or_else(|| rejected("This scan profile does not exist"))
    }

    async fn run(&self, plan: Plan, session: P::Session, cancel: CancellationToken, scan_id: i64) {
        let report = |phase, probed, hosts: &std::collections::BTreeMap<Ipv4Addr, HostObservation>| {
            self.update(phase, |state| {
                state.scan.hosts_probed = probed;
                state.scan.hosts_found = u32::try_from(hosts.len()).unwrap_or(u32::MAX);
                state.hosts = hosts.values().cloned().collect();
            });
        };
        let findings = discovery::run(&plan, &session, &self.inspector, &cancel, &report).await;
        let hosts: Vec<_> = findings.hosts.into_values().collect();
        self.update(ScanPhase::Saving, |state| state.hosts.clone_from(&hosts));
        let outcome = ScanOutcome {
            status: if findings.cancelled { ScanStatus::Cancelled } else { ScanStatus::Completed },
            hosts_probed: findings.probed,
            hosts,
            covered: if findings.cancelled { vec![] } else { plan.target.hosts().collect() },
            error: None,
        };
        let finished = match self.repository.finish(scan_id, outcome).await {
            Ok(scan) => Ok(scan),
            Err(error) => {
                tracing::error!(%error, scan_id, "scan results could not be saved");
                let failed = ScanOutcome {
                    status: ScanStatus::Failed,
                    hosts_probed: findings.probed,
                    hosts: vec![],
                    covered: vec![],
                    error: Some(error.message.clone()),
                };
                self.repository.finish(scan_id, failed).await.map_err(|_| error)
            }
        };
        let state = {
            let mut slot = self.slot();
            let Slot::Running(mut current) = std::mem::replace(&mut *slot, Slot::Idle(None)) else { return };
            match finished {
                Ok(scan) => current.state.scan = scan,
                Err(error) => {
                    current.state.scan.status = ScanStatus::Failed;
                    current.state.scan.error = Some(error.message);
                }
            }
            let state = current.state.clone();
            *slot = Slot::Idle(Some(current));
            state
        };
        (self.notify)(&state);
    }

    /// Changes the state and tells the UI: at once for a new phase, otherwise a few times per second.
    fn update(&self, phase: ScanPhase, change: impl FnOnce(&mut ScanState)) {
        let state = {
            let mut slot = self.slot();
            let Slot::Running(current) = &mut *slot else { return };
            let due = current.reported_at.is_none_or(|at| at.elapsed() >= REPORT_EVERY);
            if !due && phase == current.state.phase {
                // Skipped updates are not lost: the next one carries the complete state.
                return;
            }
            current.state.phase = phase;
            change(&mut current.state);
            current.reported_at = Some(Instant::now());
            current.state.clone()
        };
        (self.notify)(&state);
    }
}

fn plan(interface: NetworkInterface, request: &ScanRequest, config: ScanConfig) -> AppResult<(Plan, String)> {
    if interface.status != LinkStatus::Up {
        return Err(rejected(format!("{} is not connected", interface.name)));
    }
    if interface.kind == InterfaceKind::Loopback {
        return Err(rejected("Loopback only reaches this computer. Choose another interface"));
    }
    let own: Vec<(Ipv4Addr, ipnet::Ipv4Net)> = interface
        .ipv4
        .iter()
        .filter_map(|address| match address.address {
            IpAddr::V4(ip) => Some((ip, ipnet::Ipv4Net::new(ip, address.prefix_length).ok()?)),
            IpAddr::V6(_) => None,
        })
        .collect();
    let Some((first_ip, first_net)) = own.first().copied() else {
        return Err(rejected(format!("{} has no IPv4 address", interface.name)));
    };
    let requested = request.target.as_deref().map(str::trim).filter(|target| !target.is_empty());
    let range = requested.map_or_else(|| first_net.trunc().to_string(), str::to_owned);
    let target = ScanTarget::new(&range, &config.excludes, request.large_range_confirmed).map_err(refusal)?;
    let home = own.iter().find(|(_, net)| net.contains(&target.range));
    let (source, network) = home.copied().unwrap_or((first_ip, first_net));
    let gateway = interface.gateways.iter().find_map(|gateway| match gateway {
        IpAddr::V4(ip) => Some(*ip),
        IpAddr::V6(_) => None,
    });
    let is_on_link = home.is_some() && interface.kind != InterfaceKind::Vpn;
    let scope = ScanScope { interface, source, is_on_link };
    Ok((Plan { scope, target, config, gateway }, network.trunc().to_string()))
}

/// The gateway's MAC tells apart networks that use the same addresses.
pub(crate) async fn mac_of(session: &impl ProbeSession, ip: Ipv4Addr) -> Option<String> {
    let deadline = Instant::now() + GATEWAY_ANSWER;
    if let Some(mac) = session.solicit(ip).await {
        return Some(mac);
    }
    let _ = session.ping(ip, Duration::from_millis(500)).await;
    loop {
        let neighbors = session.neighbors().await;
        let entry = neighbors.into_iter().find(|neighbor| neighbor.ip == ip);
        match entry {
            Some(neighbor) if neighbor.state == NeighborState::Confirmed || Instant::now() >= deadline => {
                return neighbor.mac;
            }
            None if Instant::now() >= deadline => return None,
            _ => sleep(Duration::from_millis(100)).await,
        }
    }
}

fn rejected(message: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::ScanRejected, message)
}

fn refusal(reason: ScanRejection) -> AppError {
    let code = match reason {
        ScanRejection::NeedsConfirmation(..) => ErrorCode::ScanNeedsConfirmation,
        _ => ErrorCode::ScanRejected,
    };
    AppError::new(code, reason.to_string())
}

#[cfg(test)]
mod tests;
