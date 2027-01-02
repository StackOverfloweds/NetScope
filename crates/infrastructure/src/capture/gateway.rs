//! Everything that the own routers tell about the traffic, whatever kind of router they are.
//! Two routers in a row see the same traffic, so only one is shown: for the details the nearest one that
//! tells them, because it knows the devices, and for the total the last one, which everything passes.
//! Copies of packets say the most, then summaries of connections, then only the total.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    net::{IpAddr, Ipv4Addr},
    sync::Arc,
    time::Duration,
};

use ipnet::IpNet;
use netscope_application::{
    AppError, AppResult, ErrorCode,
    ports::{GatewayStatus, Observed, Traffic},
};
use netscope_domain::{
    activity::{LOCAL_NETWORK, Recognized, WHOLE_CONNECTION, recognize},
    network::NetworkInterface,
};
use socket2::SockRef;
use tokio::{
    net::UdpSocket,
    sync::{Semaphore, mpsc, watch},
    time::{Instant, MissedTickBehavior, interval},
};

use super::{
    netflow::{Decoder, Flow},
    traffic::{DNS, Learned, by_protocol, is_local, service, unknown},
    tzsp,
    upnp::{self, Total},
};
use crate::{
    activity::{Observations, now_ms},
    inspect::reverse_name,
};

/// The usual port for summaries.
pub const FLOW_PORT: u16 = 2055;
const QUEUE: usize = 4 << 20;
const TICK: Duration = Duration::from_secs(1);
/// What says more wins as long as it keeps coming. Routers send summaries about once a minute.
const COPIES_LAST: Duration = Duration::from_secs(30);
const NAMES_LAST: Duration = Duration::from_secs(300);
/// Devices remember an address for a while, and connections last longer.
const LEARNED_LASTS: Duration = Duration::from_secs(3600);
const MOST_LEARNED: usize = 200_000;
const FLOWS_LAST: Duration = Duration::from_secs(150);
/// A summary arrives after the traffic, so it is counted over the time after that. Longer ones would
/// stay behind too far.
const MOST_SECONDS: u64 = 60;
/// Protects against floods with invented addresses.
const MOST_WAITING: usize = 50_000;
/// Longer ones are rare, and would stay behind.
const MOST_SPREAD: u64 = 4;
const HOLD_MS: i64 = 15_000;
const SEEN_MS: i64 = 60_000;
const MOST_NAMES: usize = 20_000;
const NAMES_AT_ONCE: usize = 16;
const NAME_TAKES: Duration = Duration::from_secs(4);

pub struct Gateway {
    /// Of this computer. The router sends everything there.
    pub address: Ipv4Addr,
    /// The own ones on the way to the Internet, nearest first.
    pub routers: Vec<Ipv4Addr>,
    pub interface: NetworkInterface,
    pub networks: Vec<IpNet>,
}

fn occupied(port: u16, error: &std::io::Error) -> AppError {
    AppError::new(ErrorCode::ActivityFailed, format!("UDP port {port} could not be opened: {error}"))
        .with_remediation("Another program may use it. Close it, and try again.")
}

pub async fn start(gateway: Gateway, sender: Observations) -> AppResult<()> {
    let allowed = gateway.routers.iter().copied().map(IpAddr::V4).collect();
    let copies = tzsp::Receiver::open(gateway.address, tzsp::PORT, allowed)
        .map_err(|error| occupied(tzsp::PORT, &error))?;
    let speaker = copies.speaker();
    let socket =
        UdpSocket::bind((gateway.address, FLOW_PORT)).await.map_err(|error| occupied(FLOW_PORT, &error))?;
    // The system may allow less.
    let _ = SockRef::from(&socket).set_recv_buffer_size(QUEUE);
    let (copies_sender, copied) = mpsc::channel(16);
    let (learned_sender, learned) = mpsc::unbounded_channel();
    super::start(copies, gateway.networks.clone(), Some(learned_sender), copies_sender);
    let (total_sender, totals) = mpsc::channel(4);
    for router in &gateway.routers {
        tokio::spawn(upnp::watch(gateway.address, *router, total_sender.clone()));
    }
    let routers = gateway.routers.iter().map(|ip| Router::new(*ip, &gateway.networks)).collect();
    let names = Names::new(gateway.interface);
    tokio::spawn(run(routers, names, Inputs { socket, copied, speaker, learned, totals }, sender));
    Ok(())
}

struct Inputs {
    socket: UdpSocket,
    copied: mpsc::Receiver<AppResult<Observed>>,
    /// Whose copies these are.
    speaker: watch::Receiver<Option<IpAddr>>,
    learned: mpsc::UnboundedReceiver<Learned>,
    totals: mpsc::Receiver<(Ipv4Addr, Total)>,
}

/// What one router told.
struct Router {
    status: GatewayStatus,
    decoder: Decoder,
    flows: Flows,
    last_flow: Option<Instant>,
    /// Of the next seconds. It is asked less often than it is shown.
    totals: VecDeque<(u64, u64)>,
    held: Held,
}

impl Router {
    fn new(address: Ipv4Addr, networks: &[IpNet]) -> Self {
        let status = GatewayStatus {
            address,
            total_bps: None,
            counts_wrong: false,
            has_copies: false,
            has_flows: false,
            has_names: false,
            is_in_use: false,
        };
        Self {
            status,
            decoder: Decoder::default(),
            flows: Flows::new(address.into(), networks.to_vec()),
            last_flow: None,
            totals: VecDeque::new(),
            held: Held::default(),
        }
    }

    fn add_total(&mut self, total: Total) {
        self.status.counts_wrong = total == Total::Wrong;
        self.status.total_bps = match total {
            Total::Amount { received, sent, duration } => {
                let seconds = (duration.as_secs_f64().round() as u64).clamp(1, MOST_SPREAD);
                let part = |bytes: u64, n| bytes * (n + 1) / seconds - bytes * n / seconds;
                self.totals.extend((0..seconds).map(|n| (part(received, n), part(sent, n))));
                let bps = |bytes: u64| (bytes as f64 * 8.0 / duration.as_secs_f64().max(0.1)) as u64;
                Some((bps(received), bps(sent)))
            }
            Total::Missing | Total::Wrong => None,
        };
    }
}

fn is_recent(last: Option<Instant>, lasts: Duration) -> bool {
    last.is_some_and(|at| at.elapsed() < lasts)
}

async fn run(mut routers: Vec<Router>, mut names: Names, mut inputs: Inputs, sender: Observations) {
    let mut ticks = interval(TICK);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut buffer = vec![0; 65_535];
    let (mut last_copy, mut last_name) = (None, None);
    let mut uses: Vec<Traffic> = vec![];
    loop {
        tokio::select! {
            () = sender.closed() => break,
            Some(observed) = inputs.copied.recv() => match observed {
                Ok(Observed::Traffic { uses: found, .. }) if !found.is_empty() => {
                    // A router may send copies of DNS answers alone. They give the names, and no amounts.
                    if found.iter().any(|traffic| traffic.label.label != DNS) {
                        last_copy = Some(Instant::now());
                    }
                    uses.extend(found);
                }
                Ok(_) => {}
                Err(error) => if sender.send(Err(error)).await.is_err() { break },
            },
            Some(found) = inputs.learned.recv() => {
                last_name = Some(Instant::now());
                names.learn(found);
            }
            received = inputs.socket.recv_from(&mut buffer) => {
                // Others could invent traffic.
                let Ok((length, from)) = received else { continue };
                let Some(router) = routers.iter_mut().find(|router| from.ip() == router.status.address) else {
                    continue;
                };
                // Also when it cannot be read yet: the details are coming.
                router.last_flow = Some(Instant::now());
                for flow in router.decoder.read(&buffer[..length]) {
                    router.flows.add(&flow);
                }
            }
            Some((address, total)) = inputs.totals.recv() => {
                if let Some(router) = routers.iter_mut().find(|router| router.status.address == address) {
                    router.add_total(total);
                }
            }
            _ = ticks.tick() => {
                let speaker = *inputs.speaker.borrow();
                for router in &mut routers {
                    let status = &mut router.status;
                    let is_speaker = speaker == Some(status.address.into());
                    status.has_copies = is_speaker && is_recent(last_copy, COPIES_LAST);
                    status.has_names = is_speaker && is_recent(last_name, NAMES_LAST);
                    status.has_flows = is_recent(router.last_flow, FLOWS_LAST);
                }
                names.receive();
                let uses = collect(&mut routers, std::mem::take(&mut uses), &mut names, now_ms());
                let gateways = routers.iter().map(|router| router.status).collect();
                if sender.send(Ok(Observed::Traffic { uses, missed: 0, gateways })).await.is_err() {
                    break;
                }
            }
        }
    }
}

/// Decides which router counts, and returns what it told.
fn collect(routers: &mut [Router], copied: Vec<Traffic>, names: &mut Names, at: i64) -> Vec<Traffic> {
    let detailed = routers.iter().position(|router| router.status.has_copies || router.status.has_flows);
    let in_use = detailed.or_else(|| routers.iter().rposition(|router| router.status.total_bps.is_some()));
    let mut uses = vec![];
    for (index, router) in routers.iter_mut().enumerate() {
        let is_in_use = in_use == Some(index);
        router.status.is_in_use = is_in_use;
        // Also of the others, so that nothing piles up.
        let summaries = router.flows.take(at, names);
        let total = router.totals.pop_front().unwrap_or_default();
        let totals = router.held.take(at, total, detailed.is_some());
        if !is_in_use {
            continue;
        }
        // Copies of DNS answers alone are no measure of the traffic.
        uses = if router.status.has_copies { copied.clone() } else { summaries };
        uses.extend(totals.into_iter().map(|(at, (rx_bytes, tx_bytes))| Traffic {
            at,
            client: router.status.address.into(),
            label: service(WHOLE_CONNECTION),
            connections: 0,
            rx_bytes,
            tx_bytes,
        }));
    }
    uses
}

/// At the start, the total waits a little, because counting it and then the details would count twice.
#[derive(Default)]
struct Held {
    since: Option<i64>,
    parts: Vec<(i64, (u64, u64))>,
}

impl Held {
    /// What may be counted now.
    fn take(&mut self, at: i64, total: (u64, u64), has_details: bool) -> Vec<(i64, (u64, u64))> {
        let since = *self.since.get_or_insert(at);
        if has_details {
            self.parts.clear();
        } else if total != (0, 0) {
            self.parts.push((at, total));
        }
        if at - since < HOLD_MS { vec![] } else { std::mem::take(&mut self.parts) }
    }
}

/// Part of a summary that is still to be counted.
struct Waiting {
    client: IpAddr,
    label: Option<Recognized>,
    server: IpAddr,
    is_new: bool,
    received: u64,
    sent: u64,
    seconds: u64,
}

struct Flows {
    /// Summaries of this and the last period, because some routers send them twice.
    seen: [HashSet<Flow>; 2],
    period: i64,
    router: IpAddr,
    networks: Vec<IpNet>,
    waiting: Vec<Waiting>,
    /// The router counts where traffic enters. What leaves again is the same traffic.
    sees_ingress: bool,
}

impl Flows {
    fn new(router: IpAddr, networks: Vec<IpNet>) -> Self {
        Self { seen: Default::default(), period: 0, router, networks, waiting: vec![], sees_ingress: false }
    }

    /// Without a time, two connections could look the same by accident.
    fn is_repeated(&mut self, flow: &Flow) -> bool {
        flow.started.is_some()
            && self.seen[0].len() < MOST_WAITING
            && (self.seen[1].contains(flow) || !self.seen[0].insert(*flow))
    }

    fn add(&mut self, flow: &Flow) {
        if self.is_repeated(flow) {
            return;
        }
        self.sees_ingress |= !flow.is_egress;
        if flow.is_egress && self.sees_ingress {
            return;
        }
        let is_local = |ip: IpAddr| is_local(&self.networks, ip);
        // The address behind the router is the one of the device.
        let inner = |outer: IpAddr, inner: Option<IpAddr>| match inner {
            Some(inner) if is_local(inner) && !is_local(outer) => inner,
            _ => outer,
        };
        let from = (inner(flow.from.0, flow.inner_from), flow.from.1);
        let to = (inner(flow.to.0, flow.inner_to), flow.to.1);
        let is_for_one = |ip: IpAddr| !ip.is_multicast() && ip != IpAddr::V4(Ipv4Addr::BROADCAST);
        if !is_for_one(from.0) || !is_for_one(to.0) || self.waiting.len() >= MOST_WAITING {
            return;
        }
        let is_sent = match (is_local(from.0), is_local(to.0)) {
            (true, false) => true,
            (false, true) => false,
            // The server has the lower port.
            (true, true) => (from.1, from.0) > (to.1, to.0),
            // Nobody knows which device this belongs to.
            (false, false) => return,
        };
        let (client, server) = if is_sent { (from, to) } else { (to, from) };
        // What the router sends here to tell about the traffic is not traffic.
        let is_report = |port: u16| matches!(port, FLOW_PORT | tzsp::PORT);
        if [client.0, server.0].contains(&self.router) && (is_report(client.1) || is_report(server.1)) {
            return;
        }
        let (received, sent) = if is_sent { (flow.replied, flow.sent) } else { (flow.sent, flow.replied) };
        let label = by_protocol(flow.protocol, server.1)
            .or_else(|| is_local(server.0).then(|| service(LOCAL_NETWORK)));
        self.waiting.push(Waiting {
            client: client.0,
            label,
            server: server.0,
            is_new: is_sent,
            received,
            sent,
            seconds: flow.duration_ms.div_ceil(1000).clamp(1, MOST_SECONDS),
        });
    }

    /// The part of this second.
    fn take(&mut self, at: i64, names: &mut Names) -> Vec<Traffic> {
        let period = at / SEEN_MS;
        if period != self.period {
            self.period = period;
            self.seen.swap(0, 1);
            self.seen[0].clear();
        }
        let mut sums: HashMap<(IpAddr, Recognized), Traffic> = HashMap::new();
        self.waiting.retain_mut(|waiting| {
            let label = match &waiting.label {
                Some(label) => label.clone(),
                None => match names.of(waiting.client, waiting.server) {
                    Name::Coming => return true,
                    Name::Known(label) => waiting.label.insert(label).clone(),
                },
            };
            let (received, sent) = (waiting.received / waiting.seconds, waiting.sent / waiting.seconds);
            let sum = sums.entry((waiting.client, label.clone())).or_insert_with(|| Traffic {
                at,
                client: waiting.client,
                label,
                connections: 0,
                rx_bytes: 0,
                tx_bytes: 0,
            });
            sum.connections += u32::from(std::mem::take(&mut waiting.is_new));
            sum.rx_bytes += received;
            sum.tx_bytes += sent;
            waiting.received -= received;
            waiting.sent -= sent;
            waiting.seconds -= 1;
            waiting.seconds > 0
        });
        sums.into_values().collect()
    }
}

enum Name {
    Known(Recognized),
    Coming,
}

/// Summaries have no names, so the address of the server has to tell whose it is.
struct Names {
    interface: Arc<NetworkInterface>,
    /// What a device looked up, if the router sends DNS answers.
    learned: HashMap<(IpAddr, IpAddr), (Recognized, Instant)>,
    /// `None` while it is looked up.
    known: HashMap<IpAddr, Option<Recognized>>,
    limit: Arc<Semaphore>,
    sender: mpsc::UnboundedSender<(IpAddr, Recognized)>,
    receiver: mpsc::UnboundedReceiver<(IpAddr, Recognized)>,
}

impl Names {
    fn new(interface: NetworkInterface) -> Self {
        let (sender, receiver) = mpsc::unbounded_channel();
        let limit = Arc::new(Semaphore::new(NAMES_AT_ONCE));
        Self {
            interface: Arc::new(interface),
            learned: HashMap::new(),
            known: HashMap::new(),
            limit,
            sender,
            receiver,
        }
    }

    fn receive(&mut self) {
        while let Ok((ip, name)) = self.receiver.try_recv() {
            self.known.insert(ip, Some(name));
        }
    }

    fn learn(&mut self, Learned { device, server, label }: Learned) {
        if self.learned.len() >= MOST_LEARNED {
            self.learned.retain(|_, (_, at)| at.elapsed() < LEARNED_LASTS);
        }
        if self.learned.len() < MOST_LEARNED {
            self.learned.insert((device, server), (label, Instant::now()));
        }
    }

    fn of(&mut self, device: IpAddr, server: IpAddr) -> Name {
        if let Some((label, at)) = self.learned.get(&(device, server))
            && at.elapsed() < LEARNED_LASTS
        {
            return Name::Known(label.clone());
        }
        match self.known.get(&server) {
            Some(Some(name)) => return Name::Known(name.clone()),
            Some(None) => return Name::Coming,
            None => {}
        }
        let IpAddr::V4(ip) = server else { return Name::Known(unknown()) };
        if self.known.len() >= MOST_NAMES {
            return Name::Known(unknown());
        }
        self.known.insert(server, None);
        let (interface, limit, sender) =
            (Arc::clone(&self.interface), Arc::clone(&self.limit), self.sender.clone());
        tokio::spawn(async move {
            let look_up = async {
                let _permit = limit.acquire().await.ok()?;
                reverse_name(&interface, ip, true).await
            };
            let name = tokio::time::timeout(NAME_TAKES, look_up).await.ok().flatten();
            let label = name.as_deref().and_then(recognize).unwrap_or_else(unknown);
            // Nobody listens after the end.
            let _ = sender.send((server, label));
        });
        Name::Coming
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const PHONE: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 5, 20));
    const SERVER: IpAddr = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 7));
    const OUTER: IpAddr = IpAddr::V4(Ipv4Addr::new(198, 51, 100, 2));
    const ROUTER: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 5, 1));

    fn flow(from: IpAddr, to: IpAddr, sent: u64, seconds: u64) -> Flow {
        let port = |ip| if ip == SERVER { 443 } else { 50_000 };
        Flow {
            from: (from, port(from)),
            to: (to, port(to)),
            inner_from: None,
            inner_to: None,
            protocol: 6,
            sent,
            replied: 0,
            started: None,
            duration_ms: seconds * 1000,
            is_egress: false,
        }
    }

    fn names() -> Names {
        let (sender, receiver) = mpsc::unbounded_channel();
        let label = recognize("edge-star.facebook.com");
        let interface = serde_json::from_value(serde_json::json!({
            "id": "eth0", "index": 2, "name": "eth0", "kind": "ethernet", "status": "up", "ipv4": [], "ipv6": [],
            "gateways": [], "dnsServers": [], "dhcp": "unknown"
        }))
        .unwrap();
        Names {
            interface: Arc::new(interface),
            learned: HashMap::new(),
            known: HashMap::from([(SERVER, label)]),
            limit: Arc::new(Semaphore::new(1)),
            sender,
            receiver,
        }
    }

    #[test]
    fn a_download_belongs_to_the_device_behind_the_router() {
        let mut flows = Flows::new(ROUTER, vec![]);
        flows.add(&Flow { inner_to: Some(PHONE), ..flow(SERVER, OUTER, 1_000, 1) });
        flows.add(&flow(PHONE, SERVER, 100, 1));
        let uses = flows.take(0, &mut names());
        assert_eq!(uses.len(), 1);
        assert_eq!((uses[0].client, uses[0].label.label.as_str()), (PHONE, "Facebook"));
        assert_eq!((uses[0].connections, uses[0].rx_bytes, uses[0].tx_bytes), (1, 1_000, 100));
    }

    #[test]
    fn a_summary_that_comes_twice_counts_once() {
        let mut flows = Flows::new(ROUTER, vec![]);
        let first = Flow { started: Some(5), ..flow(PHONE, SERVER, 1_000, 1) };
        let sent = |flows: &mut Flows, at| -> u64 {
            flows.take(at, &mut names()).iter().map(|part| part.tx_bytes).sum()
        };
        flows.add(&first);
        flows.add(&first);
        assert_eq!(sent(&mut flows, SEEN_MS), 1_000);
        flows.add(&first);
        flows.add(&Flow { started: Some(9), ..first });
        assert_eq!(sent(&mut flows, SEEN_MS + 1), 1_000);
    }

    #[test]
    fn the_total_counts_only_without_details() {
        let mut held = Held::default();
        assert!(held.take(0, (5, 1), false).is_empty());
        assert_eq!(held.take(HOLD_MS, (7, 1), false), [(0, (5, 1)), (HOLD_MS, (7, 1))]);
        // Later ones do not wait.
        assert_eq!(held.take(HOLD_MS + 1, (9, 1), false), [(HOLD_MS + 1, (9, 1))]);
        assert!(held.take(HOLD_MS + 2, (9, 1), true).is_empty());
        let mut held = Held::default();
        held.take(0, (5, 1), false);
        assert!(held.take(1, (5, 1), true).is_empty() && held.take(HOLD_MS, (0, 0), false).is_empty());
    }

    #[test]
    fn a_total_is_spread_over_its_time_and_complete() {
        let mut router = Router::new(Ipv4Addr::new(192, 168, 5, 1), &[]);
        router.add_total(Total::Amount { received: 11, sent: 3, duration: Duration::from_millis(2040) });
        assert_eq!(router.totals, [(5, 1), (6, 2)]);
    }

    #[test]
    fn two_routers_in_a_row_count_once() {
        let address = |last| Ipv4Addr::new(192, 168, last, 1);
        let mut routers = [Router::new(address(5), &[]), Router::new(address(1), &[])];
        let amount = |received| Total::Amount { received, sent: 1, duration: TICK };
        // Without details, the last router knows the whole connection.
        routers[0].add_total(amount(5));
        routers[1].add_total(amount(9));
        assert!(collect(&mut routers, vec![], &mut names(), 0).is_empty());
        let uses = collect(&mut routers, vec![], &mut names(), HOLD_MS);
        assert_eq!(
            uses.iter().map(|part| (part.client, part.rx_bytes)).collect::<Vec<_>>(),
            [(address(1).into(), 9)]
        );
        // One that counts wrong is left out.
        routers[1].add_total(Total::Wrong);
        collect(&mut routers, vec![], &mut names(), HOLD_MS);
        assert!(routers[0].status.is_in_use && routers[1].status.counts_wrong);
        // With details, the nearest router knows the devices.
        for router in &mut routers {
            router.flows.add(&flow(PHONE, SERVER, 1_000, 1));
            router.status.has_flows = true;
        }
        let uses = collect(&mut routers, vec![], &mut names(), 2 * HOLD_MS);
        assert_eq!(
            uses.iter().map(|part| (part.client, part.tx_bytes)).collect::<Vec<_>>(),
            [(PHONE, 1_000)]
        );
        assert!(routers[0].status.is_in_use && !routers[1].status.is_in_use);
        assert!(collect(&mut routers, vec![], &mut names(), 3 * HOLD_MS).is_empty());
    }

    #[test]
    fn what_a_device_looked_up_says_more_than_the_address() {
        let mut flows = Flows::new(ROUTER, vec![]);
        let mut names = names();
        names.learn(Learned {
            device: PHONE,
            server: SERVER,
            label: recognize("www.instagram.com").unwrap(),
        });
        flows.add(&flow(PHONE, SERVER, 1_000, 1));
        assert_eq!(flows.take(0, &mut names)[0].label.label, "Instagram");
    }

    #[test]
    fn a_long_connection_is_counted_over_time_and_completely() {
        let mut flows = Flows::new(ROUTER, vec![]);
        flows.add(&Flow { replied: 7, ..flow(PHONE, SERVER, 1_000, 7) });
        let amounts: Vec<_> =
            (0..8).flat_map(|_| flows.take(0, &mut names())).map(|part| part.tx_bytes).collect();
        assert_eq!(amounts.len(), 7);
        assert_eq!(amounts.iter().sum::<u64>(), 1_000);
        assert!(amounts.iter().all(|amount| (142..=143).contains(amount)));
    }

    #[test]
    fn the_same_traffic_counts_once() {
        let mut flows = Flows::new(ROUTER, vec![]);
        flows.add(&flow(PHONE, SERVER, 1_000, 1));
        flows.add(&Flow { is_egress: true, ..flow(PHONE, SERVER, 1_000, 1) });
        // Already translated, so the device is not known.
        flows.add(&flow(OUTER, SERVER, 1_000, 1));
        flows.add(&Flow { to: (PHONE, FLOW_PORT), ..flow(ROUTER, PHONE, 500, 1) });
        assert_eq!(flows.take(0, &mut names()).iter().map(|part| part.tx_bytes).sum::<u64>(), 1_000);
    }
}
