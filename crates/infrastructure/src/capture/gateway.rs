//! Everything that the gateway router tells about the traffic, whatever kind of router it is.
//! Copies of packets say the most, then summaries of connections, then only the total.

use std::{
    collections::{HashMap, HashSet},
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
    sync::{Semaphore, mpsc},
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
const HOLD_MS: i64 = 15_000;
const SEEN_MS: i64 = 60_000;
const MOST_NAMES: usize = 20_000;
const NAMES_AT_ONCE: usize = 16;
const NAME_TAKES: Duration = Duration::from_secs(4);

pub struct Gateway {
    /// Of this computer. The router sends everything there.
    pub address: Ipv4Addr,
    pub router: Ipv4Addr,
    pub interface: NetworkInterface,
    pub networks: Vec<IpNet>,
}

fn occupied(port: u16, error: &std::io::Error) -> AppError {
    AppError::new(ErrorCode::ActivityFailed, format!("UDP port {port} could not be opened: {error}"))
        .with_remediation("Another program may use it. Close it, and try again.")
}

pub async fn start(gateway: Gateway, sender: Observations) -> AppResult<()> {
    let copies = tzsp::Receiver::open(gateway.address, tzsp::PORT, gateway.router.into())
        .map_err(|error| occupied(tzsp::PORT, &error))?;
    let socket =
        UdpSocket::bind((gateway.address, FLOW_PORT)).await.map_err(|error| occupied(FLOW_PORT, &error))?;
    // The system may allow less.
    let _ = SockRef::from(&socket).set_recv_buffer_size(QUEUE);
    let (copies_sender, copies_receiver) = mpsc::channel(16);
    let (learned_sender, learned) = mpsc::unbounded_channel();
    super::start(copies, gateway.networks.clone(), Some(learned_sender), copies_sender);
    let (total_sender, total_receiver) = mpsc::channel(4);
    tokio::spawn(upnp::watch(gateway.address, gateway.router, total_sender));
    tokio::spawn(run(gateway, socket, copies_receiver, learned, total_receiver, sender));
    Ok(())
}

async fn run(
    gateway: Gateway,
    socket: UdpSocket,
    mut copies: mpsc::Receiver<AppResult<Observed>>,
    mut learned: mpsc::UnboundedReceiver<Learned>,
    mut totals: mpsc::Receiver<Total>,
    sender: Observations,
) {
    let mut ticks = interval(TICK);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut buffer = vec![0; 65_535];
    let mut decoder = Decoder::default();
    let mut flows = Flows::new(gateway.router.into(), gateway.networks);
    let mut names = Names::new(gateway.interface);
    let mut status = GatewayStatus {
        address: gateway.router,
        total_bps: None,
        has_copies: false,
        has_flows: false,
        has_names: false,
    };
    let (mut last_copy, mut last_flow, mut last_name) = (None, None, None);
    let mut held = Held::default();
    let mut uses: Vec<Traffic> = vec![];
    let is_recent = |last: Option<Instant>, lasts| last.is_some_and(|at| at.elapsed() < lasts);
    loop {
        tokio::select! {
            () = sender.closed() => break,
            Some(observed) = copies.recv() => match observed {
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
            Some(found) = learned.recv() => {
                last_name = Some(Instant::now());
                names.learn(found);
            }
            received = socket.recv_from(&mut buffer) => {
                // Others could invent traffic.
                let Ok((length, from)) = received else { continue };
                if from.ip() != IpAddr::V4(gateway.router) {
                    continue;
                }
                // Also when it cannot be read yet: the details are coming.
                last_flow = Some(Instant::now());
                let found = decoder.read(&buffer[..length]);
                for flow in found {
                    flows.add(&flow);
                }
            }
            Some(total) = totals.recv() => match total {
                Total::Amount { received, sent, duration } => {
                    let bps = |bytes: u64| (bytes as f64 * 8.0 / duration.as_secs_f64().max(0.1)) as u64;
                    status.total_bps = Some((bps(received), bps(sent)));
                    flows.total.0 += received;
                    flows.total.1 += sent;
                }
                Total::Missing => status.total_bps = None,
            },
            _ = ticks.tick() => {
                status.has_copies = is_recent(last_copy, COPIES_LAST);
                status.has_flows = is_recent(last_flow, FLOWS_LAST);
                status.has_names = is_recent(last_name, NAMES_LAST);
                let at = now_ms();
                names.receive();
                let summaries = flows.take(at, &mut names);
                if !status.has_copies {
                    // Copies of DNS answers alone are no measure of the traffic.
                    uses.clear();
                    uses.extend(summaries);
                }
                let total = std::mem::take(&mut flows.total);
                let has_details = status.has_copies || status.has_flows;
                uses.extend(held.take(at, total, has_details).map(|(at, (rx_bytes, tx_bytes))| Traffic {
                    at,
                    client: gateway.router.into(),
                    label: service(WHOLE_CONNECTION),
                    connections: 0,
                    rx_bytes,
                    tx_bytes,
                }));
                let observed = Observed::Traffic { uses: std::mem::take(&mut uses), missed: 0, gateway: Some(status) };
                if sender.send(Ok(observed)).await.is_err() {
                    break;
                }
            }
        }
    }
}

/// The total waits a little, because counting it and then the details would count twice.
#[derive(Default)]
struct Held(Vec<(i64, (u64, u64))>);

impl Held {
    /// What waited long enough without details.
    fn take(
        &mut self,
        at: i64,
        total: (u64, u64),
        has_details: bool,
    ) -> std::vec::IntoIter<(i64, (u64, u64))> {
        if has_details {
            self.0.clear();
        } else if total != (0, 0) {
            self.0.push((at, total));
        }
        let ready = self.0.partition_point(|(since, _)| at - since >= HOLD_MS);
        self.0.drain(..ready).collect::<Vec<_>>().into_iter()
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
    total: (u64, u64),
}

impl Flows {
    fn new(router: IpAddr, networks: Vec<IpNet>) -> Self {
        Self {
            seen: Default::default(),
            period: 0,
            router,
            networks,
            waiting: vec![],
            sees_ingress: false,
            total: (0, 0),
        }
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
        assert_eq!(held.take(0, (5, 1), false).count(), 0);
        assert_eq!(held.take(HOLD_MS, (7, 1), false).collect::<Vec<_>>(), [(0, (5, 1))]);
        assert_eq!(held.take(HOLD_MS + 1, (9, 1), true).count(), 0);
        assert_eq!(held.take(3 * HOLD_MS, (0, 0), false).count(), 0);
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
