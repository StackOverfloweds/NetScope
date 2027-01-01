//! Runs the tests that a user starts by hand. Only one runs at a time, because they disturb each other.

mod check;
mod measure;

use std::{
    net::{IpAddr, Ipv4Addr},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use netscope_domain::{
    diagnostics::{
        DiagnosticRequest, DiagnosticResult, LAN_SECONDS, PING_COUNT, PING_INTERVAL_MS, RunStatus,
        SpeedSource,
    },
    network::{InterfaceKind, NetworkInterface},
};
use serde::{Deserialize, Serialize};
use specta::Type;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::{
    AppError, AppResult, ErrorCode,
    ports::{DiagnosticRepository, HostProbe, LanSpeedMeter, NetworkTester, PathProbe, ScanScope},
};

const REPORT_EVERY: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticRun {
    /// `None` until the run is saved.
    pub id: Option<i64>,
    pub request: DiagnosticRequest,
    pub status: RunStatus,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    /// What is known so far.
    pub result: Option<DiagnosticResult>,
    pub error: Option<AppError>,
}

/// Where the tests run from.
#[derive(Debug, Clone, Default)]
pub struct Surroundings {
    /// `None` without a connection, which is something a connection check can report.
    pub interface: Option<NetworkInterface>,
    /// Devices that were online at the last scan, to tell a broken gateway from a broken network.
    pub local_devices: Vec<Ipv4Addr>,
}

struct Current {
    run: DiagnosticRun,
    cancel: CancellationToken,
    reported_at: Option<Instant>,
}

pub struct DiagnosticService<H, P, N, L, R> {
    hosts: H,
    path: P,
    network: N,
    lan: L,
    repository: R,
    current: Mutex<Option<Current>>,
    notify: Box<dyn Fn(&DiagnosticRun) + Send + Sync>,
}

impl<H, P, N, L, R> DiagnosticService<H, P, N, L, R>
where
    H: HostProbe,
    P: PathProbe,
    N: NetworkTester,
    L: LanSpeedMeter,
    R: DiagnosticRepository,
{
    pub fn new(
        hosts: H,
        path: P,
        network: N,
        lan: L,
        repository: R,
        notify: impl Fn(&DiagnosticRun) + Send + Sync + 'static,
    ) -> Self {
        Self { hosts, path, network, lan, repository, current: Mutex::new(None), notify: Box::new(notify) }
    }

    pub fn repository(&self) -> &R {
        &self.repository
    }

    /// Name and version of the tool for LAN tests, if it is installed.
    pub async fn lan_tool(&self) -> Option<String> {
        self.lan.version().await
    }

    /// The latest run since the app started.
    pub fn state(&self) -> Option<DiagnosticRun> {
        self.current().as_ref().map(|current| current.run.clone())
    }

    pub fn cancel(&self) {
        if let Some(current) = &*self.current() {
            current.cancel.cancel();
        }
    }

    fn current(&self) -> MutexGuard<'_, Option<Current>> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Checks the request and continues in the background.
    pub fn start(
        self: &Arc<Self>,
        surroundings: Surroundings,
        request: DiagnosticRequest,
    ) -> AppResult<DiagnosticRun> {
        let request = checked(request)?;
        if surroundings.interface.is_none() && request != DiagnosticRequest::Check {
            return Err(rejected("This computer is not connected to a network")
                .with_remediation("Connect to a network, or choose an interface in Network Discovery."));
        }
        let run = DiagnosticRun {
            id: None,
            request,
            status: RunStatus::Running,
            started_at: now_ms(),
            finished_at: None,
            result: None,
            error: None,
        };
        let cancel = CancellationToken::new();
        {
            let mut current = self.current();
            if current.as_ref().is_some_and(|current| current.run.status == RunStatus::Running) {
                return Err(rejected("Another test is still running"));
            }
            *current = Some(Current { run: run.clone(), cancel: cancel.clone(), reported_at: None });
        }
        (self.notify)(&run);
        let service = Arc::clone(self);
        let request = run.request.clone();
        tokio::spawn(async move {
            let outcome = tokio::select! {
                outcome = service.measure(&surroundings, &request) => Some(outcome),
                // Dropping a measurement closes its sockets and stops its programs.
                () = cancel.cancelled() => None,
            };
            service.finish(outcome).await;
        });
        Ok(run)
    }

    async fn measure(&self, surroundings: &Surroundings, request: &DiagnosticRequest) -> AppResult<()> {
        if let DiagnosticRequest::InternetSpeed { source } = request {
            let report = |result| self.report(DiagnosticResult::InternetSpeed(result));
            return self.network.speed(source, &report).await;
        }
        if *request == DiagnosticRequest::Check {
            return self.check(surroundings).await;
        }
        let scope = surroundings.interface.as_ref().and_then(scope_of).ok_or_else(|| {
            rejected("This computer has no IPv4 address")
                .with_remediation("Reconnect, and check whether the router hands out addresses (DHCP).")
        })?;
        match request {
            DiagnosticRequest::Ping { target, count, interval_ms } => {
                self.ping(&scope, target, *count, *interval_ms).await
            }
            DiagnosticRequest::Traceroute { target } => self.traceroute(&scope, target).await,
            DiagnosticRequest::Dns { name } => self.dns(&scope, name).await,
            DiagnosticRequest::LanSpeed { target, port, seconds } => {
                self.lan_speed(target, *port, *seconds).await
            }
            DiagnosticRequest::Check | DiagnosticRequest::InternetSpeed { .. } => Ok(()),
        }
    }

    /// Keeps what is known so far, and tells the UI a few times per second.
    fn report(&self, result: DiagnosticResult) {
        let run = {
            let mut slot = self.current();
            let Some(current) = &mut *slot else { return };
            current.run.result = Some(result);
            if current.reported_at.is_some_and(|at| at.elapsed() < REPORT_EVERY) {
                // Not lost: the next report carries everything, and so does the end.
                return;
            }
            current.reported_at = Some(Instant::now());
            current.run.clone()
        };
        (self.notify)(&run);
    }

    async fn finish(&self, outcome: Option<AppResult<()>>) {
        let Some(mut run) = self.state() else { return };
        run.finished_at = Some(now_ms());
        (run.status, run.error) = match outcome {
            Some(Ok(())) => (RunStatus::Completed, None),
            Some(Err(error)) => (RunStatus::Failed, Some(error)),
            None => (RunStatus::Cancelled, None),
        };
        match self.repository.save(&run).await {
            Ok(id) => run.id = Some(id),
            Err(error) => tracing::error!(%error, "a test result could not be saved"),
        }
        if let Some(current) = &mut *self.current() {
            current.run = run.clone();
        }
        (self.notify)(&run);
    }

    /// Accepts an address or a name.
    async fn resolve(&self, target: &str) -> AppResult<Ipv4Addr> {
        if let Ok(ip) = target.parse::<Ipv4Addr>() {
            return Ok(ip);
        }
        let addresses = self.network.addresses(target).await.map_err(|problem| {
            AppError::new(ErrorCode::DiagnosticFailed, format!("{target} could not be found: {problem}"))
                .with_remediation("Check the spelling. If every name fails, run the connection check.")
        })?;
        let ip = addresses.iter().find_map(|address| match address {
            IpAddr::V4(ip) => Some(*ip),
            IpAddr::V6(_) => None,
        });
        let ip = ip.ok_or_else(|| {
            AppError::new(
                ErrorCode::DiagnosticFailed,
                format!("{target} only has IPv6 addresses, which NetScope cannot test yet"),
            )
        })?;
        usable(ip)
    }
}

pub(crate) fn scope_of(interface: &NetworkInterface) -> Option<ScanScope> {
    let source = interface.ipv4.iter().find_map(|address| match address.address {
        IpAddr::V4(ip) => Some(ip),
        IpAddr::V6(_) => None,
    })?;
    let is_on_link = interface.kind != InterfaceKind::Vpn;
    Some(ScanScope { interface: interface.clone(), source, is_on_link })
}

fn checked(mut request: DiagnosticRequest) -> AppResult<DiagnosticRequest> {
    match &mut request {
        DiagnosticRequest::Check => {}
        DiagnosticRequest::Ping { target, count, interval_ms } => {
            *target = host(target)?;
            if !PING_COUNT.contains(count) || !PING_INTERVAL_MS.contains(interval_ms) {
                return Err(rejected("Use 1 to 1000 pings, with 0.2 to 10 seconds between them"));
            }
        }
        DiagnosticRequest::Traceroute { target } => *target = host(target)?,
        DiagnosticRequest::Dns { name } => {
            *name = host(name)?;
            if name.parse::<IpAddr>().is_ok() {
                return Err(rejected("Enter a name, such as example.com, instead of an address"));
            }
        }
        DiagnosticRequest::LanSpeed { target, port, seconds } => {
            *target = host(target)?;
            if *port == 0 || !LAN_SECONDS.contains(seconds) {
                return Err(rejected("Use a port from 1 to 65535, and 1 to 60 seconds"));
            }
        }
        DiagnosticRequest::InternetSpeed { source: SpeedSource::MLab { accepts_publication } } => {
            if !*accepts_publication {
                return Err(rejected("Measurement Lab needs your agreement before a test"));
            }
        }
        DiagnosticRequest::InternetSpeed { source: SpeedSource::Own { url } } => {
            *url = url.trim().to_owned();
            let is_known = ["http://", "https://", "ws://", "wss://"]
                .iter()
                .any(|scheme| url.strip_prefix(scheme).is_some_and(|rest| !rest.is_empty()));
            if !is_known || url.len() > 2000 {
                return Err(rejected("The address must start with https://, http://, wss:// or ws://"));
            }
        }
    }
    Ok(request)
}

/// The characters of names and addresses. Nothing that could be read as an option or a path.
fn host(text: &str) -> AppResult<String> {
    let text = text.trim().trim_end_matches('.');
    let is_valid = (1..=253).contains(&text.len())
        && !text.starts_with('-')
        && text.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    if !is_valid {
        return Err(rejected("Enter an IPv4 address or a name, such as 192.168.1.1 or example.com"));
    }
    if let Ok(ip) = text.parse::<Ipv4Addr>() {
        usable(ip)?;
    }
    Ok(text.to_ascii_lowercase())
}

fn usable(ip: Ipv4Addr) -> AppResult<Ipv4Addr> {
    if ip.is_loopback() {
        return Err(rejected("This address is this computer itself, which says nothing about the network"));
    }
    if ip.is_multicast() || ip.is_broadcast() || ip.is_unspecified() {
        return Err(rejected("This address does not belong to a single device"));
    }
    Ok(ip)
}

fn rejected(message: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::DiagnosticRejected, message)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests;
