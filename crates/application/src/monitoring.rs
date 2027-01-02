//! Watches the connection in the background, and notices outages and recoveries.

pub(crate) mod checks;
#[cfg(test)]
mod tests;

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use netscope_domain::{
    diagnostics::PingSummary,
    monitoring::{
        Health, HealthInput, MonitorEvent, MonitorStatus, MonitoringSettings, TargetKind, TargetState, assess,
    },
};
use serde::{Deserialize, Serialize};
use specta::Type;
use tokio::{
    sync::watch,
    time::{Instant, sleep_until},
};

use crate::{
    AppResult,
    ports::{
        Counters, HostProbe, MonitorContext, MonitorRepository, NetworkIdentity, NetworkTester, NewSample,
        ScanScope, TrafficMeter,
    },
};

/// Enough pings to notice a loss of a few percent.
const WINDOW: usize = 60;
/// Every failed check already consists of several lost packets.
const FAILURES_UNTIL_DOWN: u32 = 2;
const MAINTAIN_EVERY: Duration = Duration::from_secs(60);
/// An older speed test says little about today.
const SPEED_TEST_COUNTS_FOR_MS: i64 = 24 * 3600 * 1000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MonitorState {
    pub status: MonitorStatus,
    pub started_at: Option<i64>,
    pub checked_at: Option<i64>,
    pub network_id: Option<i64>,
    pub targets: Vec<TargetState>,
    /// Bits per second through the interface of this computer.
    pub rx_bps: Option<u64>,
    pub tx_bps: Option<u64>,
    pub health: Option<Health>,
    /// The latest outage or recovery since the start.
    pub last_event: Option<MonitorEvent>,
    /// Why something is missing.
    pub warning: Option<String>,
}

impl MonitorState {
    fn with_status(status: MonitorStatus) -> Self {
        Self {
            status,
            started_at: None,
            checked_at: None,
            network_id: None,
            targets: vec![],
            rx_bps: None,
            tx_bps: None,
            health: None,
            last_event: None,
            warning: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Control {
    Run,
    Pause,
    Stop,
}

struct Shared {
    state: MonitorState,
    control: Option<watch::Sender<Control>>,
}

pub struct MonitorService<C, H, N, T, R> {
    context: C,
    hosts: H,
    network: N,
    traffic: T,
    repository: R,
    shared: Mutex<Shared>,
    notify: Box<dyn Fn(&MonitorState) + Send + Sync>,
}

/// Something that is checked again and again.
struct Target {
    id: i64,
    kind: TargetKind,
    device_id: Option<i64>,
    address: String,
    window: VecDeque<Option<u32>>,
    has_answered: bool,
    failures: u32,
    failed_at: i64,
    answered_at: Option<i64>,
    is_up: Option<bool>,
    since: Option<i64>,
}

impl Target {
    /// Returns an event when it went down or came back.
    fn apply(&mut self, is_up: bool, at: i64) -> Option<MonitorEvent> {
        let was_up = self.is_up;
        let mut lasted_ms = None;
        let changed_at = if is_up {
            self.failures = 0;
            self.answered_at = Some(at);
            if was_up == Some(false) {
                lasted_ms = self.since.map(|since| at - since);
            }
            at
        } else {
            if self.failures == 0 {
                self.failed_at = at;
            }
            self.failures += 1;
            let needed = match self.kind {
                // The OS knows this for certain.
                TargetKind::Interface => 1,
                _ => FAILURES_UNTIL_DOWN,
            };
            if self.failures < needed {
                return None;
            }
            self.failed_at
        };
        if was_up == Some(is_up) {
            return None;
        }
        self.is_up = Some(is_up);
        self.since = Some(changed_at);
        // Being there at the start is no recovery.
        if is_up && was_up.is_none() {
            return None;
        }
        Some(MonitorEvent {
            is_recovery: is_up,
            target: self.kind,
            device_id: self.device_id,
            address: self.address.clone(),
            occurred_at: changed_at,
            lasted_ms,
        })
    }

    fn push(&mut self, sample: Option<u32>) {
        self.has_answered |= sample.is_some();
        if self.window.len() == WINDOW {
            self.window.pop_front();
        }
        self.window.push_back(sample);
    }

    fn summary(&self) -> PingSummary {
        PingSummary::of(&self.window.iter().copied().collect::<Vec<_>>())
    }

    fn state(&self) -> TargetState {
        TargetState {
            kind: self.kind,
            device_id: self.device_id,
            address: self.address.clone(),
            is_up: self.is_up,
            since: self.since,
            last_us: self.window.back().copied().flatten(),
            summary: self.summary(),
        }
    }
}

/// Monitoring of one network. Another network starts another session.
struct Session<P> {
    id: i64,
    network_id: i64,
    scope: ScanScope,
    probe: P,
    /// Why pings do not work, if they do not.
    ping_problem: Option<String>,
}

struct Run<P> {
    session: Option<Session<P>>,
    targets: Vec<Target>,
    counters: Option<(String, Counters, Instant)>,
    maintained_at: Option<Instant>,
    download_bps: Option<u64>,
    last_event: Option<MonitorEvent>,
    started_at: i64,
}

impl<C, H, N, T, R> MonitorService<C, H, N, T, R>
where
    C: MonitorContext,
    H: HostProbe,
    N: NetworkTester,
    T: TrafficMeter,
    R: MonitorRepository,
{
    pub fn new(
        context: C,
        hosts: H,
        network: N,
        traffic: T,
        repository: R,
        notify: impl Fn(&MonitorState) + Send + Sync + 'static,
    ) -> Self {
        let state = MonitorState::with_status(MonitorStatus::Stopped);
        Self {
            context,
            hosts,
            network,
            traffic,
            repository,
            shared: Mutex::new(Shared { state, control: None }),
            notify: Box::new(notify),
        }
    }

    pub fn repository(&self) -> &R {
        &self.repository
    }

    pub fn state(&self) -> MonitorState {
        self.shared().state.clone()
    }

    fn shared(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts, or goes on after a pause.
    pub fn start(self: &Arc<Self>) -> MonitorState {
        let state = {
            let mut shared = self.shared();
            if let Some(control) = &shared.control
                && control.send(Control::Run).is_ok()
            {
                shared.state.status = MonitorStatus::Running;
            } else {
                let (sender, receiver) = watch::channel(Control::Run);
                shared.control = Some(sender);
                shared.state = MonitorState {
                    started_at: Some(now_ms()),
                    ..MonitorState::with_status(MonitorStatus::Running)
                };
                tokio::spawn(Arc::clone(self).run(receiver));
            }
            shared.state.clone()
        };
        (self.notify)(&state);
        state
    }

    pub fn pause(&self) {
        self.control(Control::Pause, MonitorStatus::Paused);
    }

    pub fn stop(&self) {
        self.control(Control::Stop, MonitorStatus::Stopped);
        self.shared().control = None;
    }

    fn control(&self, control: Control, status: MonitorStatus) {
        let state = {
            let mut shared = self.shared();
            let Some(sender) = &shared.control else { return };
            let _ = sender.send(control);
            shared.state.status = status;
            if status == MonitorStatus::Stopped {
                shared.state = MonitorState::with_status(status);
            }
            shared.state.clone()
        };
        (self.notify)(&state);
    }

    /// Applies changed settings or devices without waiting for the next check.
    pub fn reload(&self) {
        if let Some(control) = &self.shared().control {
            control.send_modify(|_| ());
        }
    }

    async fn run(self: Arc<Self>, mut control: watch::Receiver<Control>) {
        let mut run = Run {
            session: None,
            targets: vec![],
            counters: None,
            maintained_at: None,
            download_bps: None,
            last_event: None,
            started_at: now_ms(),
        };
        let mut settings = MonitoringSettings::default();
        let mut checked_at: Option<Instant> = None;
        loop {
            let wanted = *control.borrow_and_update();
            match wanted {
                Control::Run => {}
                Control::Pause => {
                    self.repository_result(self.repository.set_paused(true).await);
                    if control.changed().await.is_err() {
                        break;
                    }
                    self.repository_result(self.repository.set_paused(false).await);
                    // The traffic during the pause would look like one moment of high speed.
                    run.counters = None;
                    checked_at = None;
                    continue;
                }
                Control::Stop => break,
            }
            match self.context.settings().await {
                Ok(current) => settings = current,
                Err(error) => tracing::error!(%error, "monitoring settings could not be read"),
            }
            let interval = Duration::from_secs(settings.interval_seconds.into());
            let due = checked_at.map_or_else(Instant::now, |checked| checked + interval);
            tokio::select! {
                biased;
                changed = control.changed() => if changed.is_err() { break } else { continue },
                () = sleep_until(due) => {}
            }
            checked_at = Some(Instant::now());
            tokio::select! {
                biased;
                // Applied by the next turn of the loop. The unfinished check is not counted.
                changed = control.changed() => if changed.is_err() { break },
                state = self.check(&mut run, &settings) => self.publish(state, &control),
            }
        }
        self.repository_result(self.repository.end_sessions().await);
    }

    fn publish(&self, mut state: MonitorState, control: &watch::Receiver<Control>) {
        {
            let mut shared = self.shared();
            // The user stopped or paused while the check was finishing.
            if *control.borrow() != Control::Run {
                return;
            }
            state.status = MonitorStatus::Running;
            shared.state = state.clone();
        }
        (self.notify)(&state);
    }

    fn repository_result(&self, result: AppResult<()>) -> Option<String> {
        let error = result.err()?;
        tracing::error!(%error, "monitoring history could not be written");
        Some(format!("The history is not being saved. {}", error.message))
    }

    async fn check(&self, run: &mut Run<H::Session>, settings: &MonitoringSettings) -> MonitorState {
        let at = now_ms();
        let mut warning = None;
        let interface = match self.context.interface().await {
            Ok(interface) => interface,
            Err(error) => {
                // Not knowing the state is different from being offline.
                return MonitorState { warning: Some(error.message), ..self.describe(run, settings, None) };
            }
        };
        let scope = interface.as_ref().and_then(checks::usable_scope);
        if let Some(scope) = &scope
            && let Err(error) = self.follow(run, scope, settings).await
        {
            warning = self.repository_result(Err(error));
        }
        let mut samples = vec![];
        let mut events = vec![];
        self.check_interface(run, scope.as_ref(), at, &mut samples, &mut events);
        if scope.is_some() {
            self.check_targets(run, at, &mut samples, &mut events).await;
        } else {
            // Nothing can be said about what is behind a missing connection.
            for target in run.targets.iter_mut().filter(|target| target.kind != TargetKind::Interface) {
                if target.is_up == Some(true) {
                    (target.is_up, target.since, target.failures) = (None, None, 0);
                }
            }
        }
        if let Some(session) = &run.session {
            let saved = self.repository.record(session.network_id, at, &samples, &events).await;
            warning = self.repository_result(saved).or(warning);
            warning = warning.or_else(|| session.ping_problem.clone());
        } else if scope.is_none() {
            warning = Some("This computer is not connected to a network".into());
        }
        // What is nearer comes first, and is the likely cause of the rest.
        if let Some(event) = events.into_iter().next() {
            run.last_event = Some(event);
        }
        if run.maintained_at.is_none_or(|maintained| maintained.elapsed() >= MAINTAIN_EVERY) {
            let is_first = run.maintained_at.is_none();
            let result = self.repository.maintain(at, settings.keep_days, is_first).await;
            warning = self.repository_result(result).or(warning);
            run.maintained_at = Some(Instant::now());
            run.download_bps = match settings.expected_download_mbps {
                Some(_) => {
                    self.repository.latest_download(at - SPEED_TEST_COUNTS_FOR_MS).await.unwrap_or_default()
                }
                None => None,
            };
        }
        MonitorState { warning, ..self.describe(run, settings, Some((at, &samples))) }
    }

    /// Begins a session in a network that is new, and adjusts what is checked.
    async fn follow(
        &self,
        run: &mut Run<H::Session>,
        scope: &ScanScope,
        settings: &MonitoringSettings,
    ) -> AppResult<()> {
        let is_same = |known: &ScanScope| {
            checks::identity_of(known, None) == checks::identity_of(scope, None)
                && known.source == scope.source
        };
        if !run.session.as_ref().is_some_and(|session| is_same(&session.scope)) {
            let (probe, warnings) = self.hosts.open(scope).await;
            let gateway_mac = checks::gateway_mac(&probe, scope).await;
            let identity: NetworkIdentity = checks::identity_of(scope, gateway_mac);
            self.repository.end_sessions().await?;
            let (id, network_id) =
                self.repository.begin_session(&identity, settings.interval_seconds * 1000).await?;
            let ping_problem = warnings.into_iter().next().map(|warning| match warning.remediation {
                Some(remediation) => format!("{} {remediation}", warning.message),
                None => warning.message,
            });
            // An outage of the interface goes on across sessions, and its end should be noticed.
            let is_known = run.session.as_ref().is_some_and(|session| session.network_id == network_id);
            run.targets.retain(|target| is_known || target.kind == TargetKind::Interface);
            run.session = Some(Session { id, network_id, scope: scope.clone(), probe, ping_problem });
            for target in &mut run.targets {
                target.id =
                    self.repository.add_target(id, target.kind, target.device_id, &target.address).await?;
            }
        }
        let Some(session) = &mut run.session else { return Ok(()) };
        session.scope = scope.clone();
        let devices = self.repository.monitored(session.network_id).await?;
        let wanted = checks::wanted_targets(scope, settings, &devices);
        run.targets.retain(|target| {
            wanted.iter().any(|(kind, device, address)| {
                (*kind, *device, address) == (target.kind, target.device_id, &target.address)
            })
        });
        for (kind, device_id, address) in wanted {
            if run.targets.iter().any(|target| (target.kind, &target.address) == (kind, &address)) {
                continue;
            }
            let id = self.repository.add_target(session.id, kind, device_id, &address).await?;
            run.targets.push(Target {
                id,
                kind,
                device_id,
                address,
                window: VecDeque::with_capacity(WINDOW),
                has_answered: false,
                failures: 0,
                failed_at: 0,
                answered_at: None,
                is_up: None,
                since: None,
            });
        }
        Ok(())
    }

    fn describe(
        &self,
        run: &Run<H::Session>,
        settings: &MonitoringSettings,
        checked: Option<(i64, &[NewSample])>,
    ) -> MonitorState {
        let find = |kind| run.targets.iter().find(|target| target.kind == kind);
        let up = |kind| find(kind).and_then(|target| target.is_up);
        let quality = [TargetKind::Internet, TargetKind::Gateway]
            .into_iter()
            .filter_map(find)
            .find(|target| target.has_answered)
            .map(Target::summary);
        let health = assess(
            &HealthInput {
                interface_up: up(TargetKind::Interface),
                gateway_up: up(TargetKind::Gateway),
                internet_up: up(TargetKind::Internet),
                dns_up: up(TargetKind::Dns),
                quality,
                download_bps: run.download_bps,
            },
            settings,
        );
        let rate = |metric| {
            let (_, samples) = checked?;
            let sample = samples.iter().find(|sample| sample.metric == metric)?;
            sample.value.map(|value| value as u64)
        };
        MonitorState {
            status: MonitorStatus::Running,
            started_at: Some(run.started_at),
            checked_at: checked.map(|(at, _)| at),
            network_id: run.session.as_ref().map(|session| session.network_id),
            targets: run.targets.iter().map(Target::state).collect(),
            rx_bps: rate(crate::ports::Metric::Received),
            tx_bps: rate(crate::ports::Metric::Sent),
            health,
            last_event: run.last_event.clone(),
            warning: None,
        }
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
}
