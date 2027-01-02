//! Collects which services the devices use, while the user wants it.

mod counter;
#[cfg(test)]
mod tests;

use std::{
    collections::{HashMap, VecDeque},
    net::{IpAddr, Ipv4Addr},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use netscope_domain::{
    activity::{
        ActivityFilter, ActivityReport, ActivitySettings, ActivitySource, Category, LOCAL_NETWORK, MINUTE_MS,
        category_of, report, steps_of,
    },
    monitoring::HistoryRange,
    network::NetworkInterface,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use tokio::{
    sync::mpsc,
    time::{Instant, MissedTickBehavior},
};
use tokio_util::sync::CancellationToken;

use counter::{Counter, OTHER};

use crate::{
    AppError, AppResult, ErrorCode,
    diagnostics::scope_of,
    monitoring::checks,
    ports::{
        ActivityRepository, Counters, CredentialStore, GatewayStatus, HostProbe, LookupSource,
        MonitorContext, Observed, SourceConfig, Traffic, TrafficMeter,
    },
};

const SAVE_EVERY: Duration = Duration::from_secs(2);
/// How often old data is deleted, and how often the network is checked, in saves.
const MAINTAIN_EVERY: u32 = 30;
const CHECK_NETWORK_EVERY: u32 = 3;
/// Reports of about one second each, over which the current speed is measured.
const LIVE_REPORTS: usize = 5;
/// Summaries arrive in lumps, about once a minute.
const LIVE_SUMMARIES: usize = 60;
const LATE_MS: i64 = 1_000;
const MOST_LIVE: usize = 200;
const DAY_MS: i64 = 24 * 60 * MINUTE_MS;

/// What a device exchanges with a service right now, in bits per second.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LiveUse {
    pub client: String,
    pub label: String,
    pub category: Category,
    pub rx_bps: u64,
    pub tx_bps: u64,
}

/// What a router on the way to the Internet tells at the moment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GatewayState {
    pub address: Ipv4Addr,
    /// Of its Internet connection, in bits per second. `None` if the router does not tell.
    pub rx_bps: Option<u64>,
    pub tx_bps: Option<u64>,
    /// It tells a total, but that does not change with the traffic.
    pub counts_wrong: bool,
    /// Copies of packets arrive, which tell the service and the device.
    pub has_copies: bool,
    /// Summaries of connections arrive, which tell the device.
    pub has_flows: bool,
    /// DNS answers arrive, which tell the service.
    pub has_names: bool,
    /// What is shown comes from this router.
    pub is_in_use: bool,
}

impl From<GatewayStatus> for GatewayState {
    fn from(status: GatewayStatus) -> Self {
        Self {
            address: status.address,
            rx_bps: status.total_bps.map(|(received, _)| received),
            tx_bps: status.total_bps.map(|(_, sent)| sent),
            counts_wrong: status.counts_wrong,
            has_copies: status.has_copies,
            has_flows: status.has_flows,
            has_names: status.has_names,
            is_in_use: status.is_in_use,
        }
    }
}

/// What went through the network card of this computer, also within the local network.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct OwnTraffic {
    pub rx_bps: u64,
    pub tx_bps: u64,
    /// Since the start.
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ActivityState {
    pub is_running: bool,
    pub source: Option<ActivitySource>,
    pub started_at: Option<i64>,
    pub network_id: Option<i64>,
    pub own_address: Option<Ipv4Addr>,
    /// What devices have to use as their DNS server, if NetScope is the server.
    pub dns_server: Option<Ipv4Addr>,
    /// Requests or connections since the start.
    pub requests: u32,
    /// Biggest first. Empty for sources that only see requests.
    pub live: Vec<LiveUse>,
    /// Internet traffic of another device was seen. Without it, this is not a place where copies arrive.
    pub sees_others: bool,
    /// Only for the source that listens to the routers, nearest first.
    pub gateways: Vec<GatewayState>,
    /// Only for the source that listens to the routers, which may tell nothing. `None` if it cannot be read.
    pub own_traffic: Option<OwnTraffic>,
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

pub struct ActivityService<C, H, L, K, M, R> {
    context: C,
    hosts: H,
    source: L,
    credentials: K,
    meter: M,
    repository: R,
    shared: Mutex<Shared>,
    notify: Box<dyn Fn(&ActivityState) + Send + Sync>,
}

fn rejected(message: &str) -> AppError {
    AppError::new(ErrorCode::ActivityRejected, message)
}

/// Bound to the address and the user, so that a saved password is never sent anywhere else.
fn reference(settings: &ActivitySettings) -> Option<String> {
    settings.needs_password().then(|| format!("activity|{}|{}", settings.url, settings.username))
}

impl<C, H, L, K, M, R> ActivityService<C, H, L, K, M, R>
where
    C: MonitorContext,
    H: HostProbe,
    L: LookupSource,
    K: CredentialStore,
    M: TrafficMeter,
    R: ActivityRepository,
{
    pub fn new(
        context: C,
        hosts: H,
        source: L,
        credentials: K,
        meter: M,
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
            meter,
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

    /// Starts collecting. Returns only after the source works. `routers` are the own ones on the way to
    /// the Internet, nearest first.
    pub async fn start(
        self: &Arc<Self>,
        request: ActivityRequest,
        routers: Vec<Ipv4Addr>,
    ) -> AppResult<ActivityState> {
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
            ActivitySource::Capture => SourceConfig::Capture {
                interface: match settings.interface.as_str() {
                    "" => interface.id.clone(),
                    chosen => chosen.to_owned(),
                },
                networks: networks_of(&interface),
            },
            ActivitySource::Gateway if routers.is_empty() => {
                return Err(rejected("This network has no gateway router"));
            }
            ActivitySource::Gateway => SourceConfig::Gateway {
                address: scope.source,
                routers,
                networks: networks_of(&interface),
                interface: Box::new(interface.clone()),
            },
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
        let own = interface.ipv4.iter().chain(&interface.ipv6).map(|own| own.address).collect();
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
                own_address: Some(scope.source),
                live: vec![],
                sees_others: false,
                gateways: vec![],
                own_traffic: None,
                dns_server: (settings.source == ActivitySource::OwnServer).then_some(scope.source),
                requests: 0,
                last_at: None,
                warning,
            };
            shared.state.clone()
        };
        let card = (settings.source == ActivitySource::Gateway).then_some(interface);
        tokio::spawn(Arc::clone(self).run(network_id, scope.source, own, card, lookups, stop));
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
        own: Vec<IpAddr>,
        card: Option<NetworkInterface>,
        mut lookups: mpsc::Receiver<AppResult<Observed>>,
        stop: CancellationToken,
    ) {
        let mut counter = Counter::default();
        let mut ticks = tokio::time::interval(SAVE_EVERY);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut number = 0_u32;
        let mut has_trouble = false;
        let mut live: VecDeque<Vec<Traffic>> = VecDeque::new();
        let mut missed = 0_u64;
        let mut routers: Vec<GatewayState> = vec![];
        let mut own_meter = OwnMeter::default();
        loop {
            tokio::select! {
                () = stop.cancelled() => break,
                received = lookups.recv() => match received {
                    Some(Ok(found)) => {
                        if std::mem::take(&mut has_trouble) {
                            self.change(|state| state.warning = None);
                        }
                        match found {
                            Observed::Lookups(lookups) => lookups.into_iter().for_each(|lookup| counter.add(lookup)),
                            Observed::Traffic { uses, missed: more, gateways } => {
                                let is_other = |traffic: &Traffic| {
                                    traffic.label.label != LOCAL_NETWORK
                                        && !own.contains(&traffic.client.to_canonical())
                                };
                                if !self.shared().state.sees_others && uses.iter().any(is_other) {
                                    self.change(|state| state.sees_others = true);
                                }
                                uses.iter().cloned().for_each(|traffic| counter.count(traffic));
                                let is_summary = |status: &GatewayStatus| {
                                    status.is_in_use && status.has_flows && !status.has_copies
                                };
                                let most =
                                    if gateways.iter().any(is_summary) { LIVE_SUMMARIES } else { LIVE_REPORTS };
                                while live.len() >= most {
                                    live.pop_front();
                                }
                                // Some is counted later, and is no part of the current speed.
                                let newest = uses.iter().map(|traffic| traffic.at).max().unwrap_or_default();
                                live.push_back(
                                    uses.into_iter().filter(|traffic| newest - traffic.at < LATE_MS).collect(),
                                );
                                routers = gateways.into_iter().map(GatewayState::from).collect();
                                if more > 0 {
                                    missed += more;
                                    self.change(|state| {
                                        state.warning = Some(format!(
                                            "{missed} packets came too fast to be read, so the real amounts are higher."
                                        ));
                                    });
                                }
                            }
                        }
                    }
                    Some(Err(error)) => {
                        has_trouble = true;
                        live.clear();
                        self.change(|state| state.warning = Some(text_of(&error)));
                    }
                    None => {
                        self.end(Some("The source of the activity ended unexpectedly.".into()));
                        break;
                    }
                },
                _ = ticks.tick() => {
                    let now_used = speeds(&live);
                    let counters = card.as_ref().and_then(|card| self.meter.counters(card));
                    let own_traffic = counters.map(|counters| own_meter.read(counters, Instant::now()));
                    let is_new = {
                        let shared = self.shared();
                        now_used != shared.state.live || routers != shared.state.gateways
                            || own_traffic != shared.state.own_traffic
                    };
                    if is_new {
                        self.change(|state| {
                            state.live = now_used;
                            state.gateways.clone_from(&routers);
                            state.own_traffic = own_traffic;
                        });
                    }
                    self.save(network_id, &mut counter).await;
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
        self.save(network_id, &mut counter).await;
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

    async fn save(&self, network_id: i64, counter: &mut Counter) {
        let counts = counter.take(now_ms());
        if counts.is_empty() {
            return;
        }
        if let Err(error) = self.repository.add(network_id, &counts).await {
            tracing::error!(%error, "activity could not be saved");
            self.change(|state| state.warning = Some(text_of(&error)));
            return;
        }
        let requests: u32 = counts.iter().map(|count| count.requests).sum();
        let last_at = counts.iter().map(|count| count.last_at).max();
        let is_flooded = std::mem::take(&mut counter.is_flooded);
        self.change(|state| {
            if is_flooded {
                state.warning =
                    Some(format!("A device sends unusually many requests. Some are counted as \"{OTHER}\"."));
            }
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

#[derive(Default)]
struct OwnMeter {
    last: Option<(Counters, Instant)>,
    traffic: OwnTraffic,
}

impl OwnMeter {
    fn read(&mut self, now: Counters, at: Instant) -> OwnTraffic {
        if let Some((old, old_at)) = self.last.replace((now, at)) {
            // Counters start again at zero when a driver is reloaded.
            let rx = now.received.saturating_sub(old.received);
            let tx = now.sent.saturating_sub(old.sent);
            let seconds = (at - old_at).as_secs_f64().max(0.1);
            let bps = |bytes: u64| (bytes as f64 * 8.0 / seconds) as u64;
            self.traffic = OwnTraffic {
                rx_bps: bps(rx),
                tx_bps: bps(tx),
                rx_bytes: self.traffic.rx_bytes + rx,
                tx_bytes: self.traffic.tx_bytes + tx,
            };
        }
        self.traffic.clone()
    }
}

fn text_of(error: &AppError) -> String {
    match &error.remediation {
        Some(remediation) => format!("{}. {remediation}", error.message.trim_end_matches('.')),
        None => error.message.clone(),
    }
}

fn speeds(live: &VecDeque<Vec<Traffic>>) -> Vec<LiveUse> {
    let mut sums: HashMap<(IpAddr, &str), LiveUse> = HashMap::new();
    for traffic in live.iter().flatten() {
        let sum = sums.entry((traffic.client, &traffic.label.label)).or_insert_with(|| LiveUse {
            client: traffic.client.to_canonical().to_string(),
            label: traffic.label.label.clone(),
            category: category_of(&traffic.label.label, traffic.label.is_known),
            rx_bps: 0,
            tx_bps: 0,
        });
        sum.rx_bps += traffic.rx_bytes;
        sum.tx_bps += traffic.tx_bytes;
    }
    let seconds = live.len().max(1) as u64;
    let mut uses: Vec<_> = sums
        .into_values()
        .map(|sum| LiveUse { rx_bps: sum.rx_bps * 8 / seconds, tx_bps: sum.tx_bps * 8 / seconds, ..sum })
        .filter(|sum| sum.rx_bps + sum.tx_bps > 0)
        .collect();
    uses.sort_by(|a, b| {
        (b.rx_bps + b.tx_bps, &a.client, &a.label).cmp(&(a.rx_bps + a.tx_bps, &b.client, &b.label))
    });
    uses.truncate(MOST_LIVE);
    uses
}

fn networks_of(interface: &NetworkInterface) -> Vec<ipnet::IpNet> {
    interface.ipv4.iter().chain(&interface.ipv6).filter_map(|own| own.network.parse().ok()).collect()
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

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
}
