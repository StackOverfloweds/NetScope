//! Collects which services the devices use, while the user wants it.

#[cfg(test)]
mod tests;

use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use netscope_domain::{
    activity::{
        ActivityCount, ActivityFilter, ActivityReport, ActivitySettings, ActivitySource, MINUTE_MS,
        recognize, report, steps_of,
    },
    monitoring::HistoryRange,
    network::NetworkInterface,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use tokio::{sync::mpsc, time::MissedTickBehavior};
use tokio_util::sync::CancellationToken;

use crate::{
    AppError, AppResult, ErrorCode,
    diagnostics::scope_of,
    monitoring::checks,
    ports::{
        ActivityRepository, CredentialStore, HostProbe, Lookup, LookupSource, MonitorContext, SourceConfig,
    },
};

const SAVE_EVERY: Duration = Duration::from_secs(2);
/// How often old data is deleted, and how often the network is checked, in saves.
const MAINTAIN_EVERY: u32 = 30;
const CHECK_NETWORK_EVERY: u32 = 3;
/// Devices ask for IPv4, IPv6 and more at the same time. That is one request here.
const SAME_REQUEST_MS: i64 = 2_000;
/// A device that floods the server must not fill the memory or the disk.
const MOST_PENDING: usize = 5_000;
const DAY_MS: i64 = 24 * 60 * MINUTE_MS;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ActivityState {
    pub is_running: bool,
    pub source: Option<ActivitySource>,
    pub started_at: Option<i64>,
    pub network_id: Option<i64>,
    /// What devices have to use as their DNS server, if NetScope is the server.
    pub dns_server: Option<Ipv4Addr>,
    /// Since the start.
    pub requests: u32,
    pub last_at: Option<i64>,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ActivityRequest {
    pub settings: ActivitySettings,
    /// `None` uses the saved one.
    pub password: Option<String>,
    /// The user manages this network and has told the people who use it.
    pub is_allowed: bool,
}

struct Shared {
    state: ActivityState,
    running: Option<CancellationToken>,
    keep_days: u32,
}

pub struct ActivityService<C, H, L, K, R> {
    context: C,
    hosts: H,
    source: L,
    credentials: K,
    repository: R,
    shared: Mutex<Shared>,
    notify: Box<dyn Fn(&ActivityState) + Send + Sync>,
}

type Pending = HashMap<(String, String, i64), ActivityCount>;

fn rejected(message: &str) -> AppError {
    AppError::new(ErrorCode::ActivityRejected, message)
}

/// Bound to the address and the user, so that a saved password is never sent anywhere else.
fn reference(settings: &ActivitySettings) -> Option<String> {
    settings.needs_url().then(|| format!("activity|{}|{}", settings.url, settings.username))
}

impl<C, H, L, K, R> ActivityService<C, H, L, K, R>
where
    C: MonitorContext,
    H: HostProbe,
    L: LookupSource,
    K: CredentialStore,
    R: ActivityRepository,
{
    pub fn new(
        context: C,
        hosts: H,
        source: L,
        credentials: K,
        repository: R,
        notify: impl Fn(&ActivityState) + Send + Sync + 'static,
    ) -> Self {
        let shared = Shared {
            state: ActivityState::default(),
            running: None,
            keep_days: ActivitySettings::default().keep_days,
        };
        Self {
            context,
            hosts,
            source,
            credentials,
            repository,
            shared: Mutex::new(shared),
            notify: Box::new(notify),
        }
    }

    fn shared(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn state(&self) -> ActivityState {
        self.shared().state.clone()
    }

    /// Starts collecting. Returns only after the source works.
    pub async fn start(self: &Arc<Self>, request: ActivityRequest) -> AppResult<ActivityState> {
        let ActivityRequest { settings, password, is_allowed } = request;
        if !is_allowed {
            return Err(rejected("Confirm that you manage this network and that its users know about this"));
        }
        if let Some(problem) = settings.problem() {
            return Err(rejected(problem));
        }
        let stop = CancellationToken::new();
        if self.shared().running.is_some() {
            return Err(rejected("Activity is already being collected"));
        }
        let interface = self
            .context
            .interface()
            .await?
            .ok_or_else(|| rejected("This computer is not connected to a network"))?;
        let scope = scope_of(&interface).ok_or_else(|| rejected("This network has no IPv4 address"))?;
        let password = match (password, reference(&settings)) {
            (Some(password), _) => Some(password),
            (None, Some(reference)) => self.credentials.load(&reference).await?,
            (None, None) => None,
        };
        let config = match settings.source {
            ActivitySource::OwnServer => own_server(&interface, scope.source),
            ActivitySource::AdguardHome => SourceConfig::AdguardHome {
                url: settings.url.clone(),
                username: settings.username.clone(),
                password: password.clone().unwrap_or_default(),
            },
            ActivitySource::PiHole => SourceConfig::PiHole {
                url: settings.url.clone(),
                password: password.clone().unwrap_or_default(),
            },
        };
        let lookups = self.source.open(config).await?;
        let mut warning = None;
        if let (Some(reference), Some(password)) = (reference(&settings), password)
            && !password.is_empty()
            && !self.credentials.save(&reference, &password).await?
        {
            warning = Some("The password is only kept until NetScope closes, because the password storage of this computer is not available.".to_owned());
        }
        let (probe, _) = self.hosts.open(&scope).await;
        let gateway_mac = checks::gateway_mac(&probe, &scope).await;
        let network_id = self.repository.network(&checks::identity_of(&scope, gateway_mac)).await?;
        let state = {
            let mut shared = self.shared();
            // Another start may have been faster.
            if shared.running.is_some() {
                return Err(rejected("Activity is already being collected"));
            }
            shared.running = Some(stop.clone());
            shared.keep_days = settings.keep_days;
            shared.state = ActivityState {
                is_running: true,
                source: Some(settings.source),
                started_at: Some(now_ms()),
                network_id: Some(network_id),
                dns_server: (settings.source == ActivitySource::OwnServer).then_some(scope.source),
                requests: 0,
                last_at: None,
                warning,
            };
            shared.state.clone()
        };
        tokio::spawn(Arc::clone(self).run(network_id, scope.source, lookups, stop));
        (self.notify)(&state);
        Ok(state)
    }

    pub fn stop(&self) {
        self.end(None);
    }

    fn end(&self, warning: Option<String>) {
        let state = {
            let mut shared = self.shared();
            let Some(running) = shared.running.take() else { return };
            running.cancel();
            shared.state = ActivityState { warning, ..ActivityState::default() };
            shared.state.clone()
        };
        (self.notify)(&state);
    }

    /// Applies how long data is kept, also while nothing is collected.
    pub async fn keep(&self, days: u32) -> AppResult<()> {
        self.shared().keep_days = days;
        self.repository.delete_before(now_ms() - i64::from(days) * DAY_MS).await
    }

    pub async fn delete_all(&self) -> AppResult<()> {
        self.repository.delete_before(i64::MAX).await
    }

    pub async fn report(
        &self,
        network_id: i64,
        range: HistoryRange,
        filter: &ActivityFilter,
    ) -> AppResult<ActivityReport> {
        let now = now_ms();
        let counts = self.repository.counts(network_id, steps_of(range, now).0).await?;
        Ok(report(&counts, filter, range, now))
    }

    async fn run(
        self: Arc<Self>,
        network_id: i64,
        address: Ipv4Addr,
        mut lookups: mpsc::Receiver<AppResult<Vec<Lookup>>>,
        stop: CancellationToken,
    ) {
        let mut pending = Pending::new();
        let mut recent: HashMap<(IpAddr, String), i64> = HashMap::new();
        let mut ticks = tokio::time::interval(SAVE_EVERY);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut number = 0_u32;
        let mut has_trouble = false;
        loop {
            tokio::select! {
                () = stop.cancelled() => break,
                received = lookups.recv() => match received {
                    Some(Ok(found)) => {
                        if std::mem::take(&mut has_trouble) {
                            self.change(|state| state.warning = None);
                        }
                        for lookup in found {
                            count(&mut pending, &mut recent, lookup);
                        }
                    }
                    Some(Err(error)) => {
                        has_trouble = true;
                        self.change(|state| state.warning = Some(text_of(&error)));
                    }
                    None => {
                        self.end(Some("The source of the activity ended unexpectedly.".into()));
                        break;
                    }
                },
                _ = ticks.tick() => {
                    self.save(network_id, &mut pending).await;
                    let now = now_ms();
                    recent.retain(|_, at| now - *at < SAME_REQUEST_MS);
                    if number.is_multiple_of(MAINTAIN_EVERY) {
                        let days = self.shared().keep_days;
                        if let Err(error) = self.keep(days).await {
                            tracing::error!(%error, "old activity could not be deleted");
                        }
                    }
                    if number.is_multiple_of(CHECK_NETWORK_EVERY) && !self.is_still_at(address).await {
                        self.end(Some("This computer left the network or got another address, so collecting stopped.".into()));
                        break;
                    }
                    number = number.wrapping_add(1);
                }
            }
        }
        self.save(network_id, &mut pending).await;
    }

    async fn is_still_at(&self, address: Ipv4Addr) -> bool {
        match self.context.interface().await {
            Ok(interface) => {
                interface.as_ref().and_then(scope_of).is_some_and(|scope| scope.source == address)
            }
            // Not being able to read it says nothing.
            Err(_) => true,
        }
    }

    async fn save(&self, network_id: i64, pending: &mut Pending) {
        if pending.is_empty() {
            return;
        }
        let counts: Vec<_> = std::mem::take(pending).into_values().collect();
        if let Err(error) = self.repository.add(network_id, &counts).await {
            tracing::error!(%error, "activity could not be saved");
            self.change(|state| state.warning = Some(text_of(&error)));
            return;
        }
        let requests: u32 = counts.iter().map(|count| count.requests).sum();
        let last_at = counts.iter().map(|count| count.last_at).max();
        self.change(|state| {
            state.requests = state.requests.saturating_add(requests);
            state.last_at = state.last_at.max(last_at);
        });
    }

    fn change(&self, change: impl FnOnce(&mut ActivityState)) {
        let state = {
            let mut shared = self.shared();
            if shared.running.is_none() {
                return;
            }
            change(&mut shared.state);
            shared.state.clone()
        };
        (self.notify)(&state);
    }
}

fn text_of(error: &AppError) -> String {
    match &error.remediation {
        Some(remediation) => format!("{}. {remediation}", error.message.trim_end_matches('.')),
        None => error.message.clone(),
    }
}

/// Requests go on to the DNS servers that this network already uses.
fn own_server(interface: &NetworkInterface, address: Ipv4Addr) -> SourceConfig {
    let is_own = |ip: &IpAddr| {
        ip.is_loopback()
            || ip.is_unspecified()
            || interface.ipv4.iter().chain(&interface.ipv6).any(|own| own.address == *ip)
    };
    let mut upstreams: Vec<IpAddr> = vec![];
    for ip in interface.dns_servers.iter().chain(&interface.gateways) {
        // Asking itself would never end. A link-local address needs more than the address.
        let is_link_local = matches!(ip, IpAddr::V6(ip) if ip.is_unicast_link_local());
        if !is_own(ip) && !is_link_local && !upstreams.contains(ip) {
            upstreams.push(*ip);
        }
    }
    let networks = interface.ipv4.iter().filter_map(|own| own.network.parse().ok()).collect();
    SourceConfig::OwnServer { address, port: 53, networks, upstreams }
}

fn count(pending: &mut Pending, recent: &mut HashMap<(IpAddr, String), i64>, lookup: Lookup) {
    let Lookup { at, client, name } = lookup;
    let Some(found) = recognize(&name) else { return };
    if recent.len() >= MOST_PENDING || pending.len() >= MOST_PENDING {
        return;
    }
    let before = recent.insert((client, name.to_ascii_lowercase()), at);
    if before.is_some_and(|before| (at - before).abs() < SAME_REQUEST_MS) {
        return;
    }
    let client = client.to_canonical().to_string();
    let minute = at.div_euclid(MINUTE_MS) * MINUTE_MS;
    let entry = pending.entry((client.clone(), found.label.clone(), minute)).or_insert(ActivityCount {
        client,
        device_id: None,
        label: found.label,
        is_known: found.is_known,
        minute,
        last_at: at,
        requests: 0,
    });
    entry.requests += 1;
    entry.last_at = entry.last_at.max(at);
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
}
