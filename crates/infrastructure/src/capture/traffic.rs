//! Adds up captured packets: who used which service, and how much.

use std::{collections::HashMap, net::IpAddr};

use ipnet::IpNet;
use netscope_application::ports::Traffic;
use netscope_domain::activity::{LOCAL_NETWORK, Recognized, recognize};
use tokio::sync::mpsc::UnboundedSender;

use super::{
    hello::{Found, Opening},
    packet::{self, End, Mac, Packet, TCP, UDP},
};

/// Protects against floods with invented addresses.
const MOST_CONNECTIONS: usize = 200_000;
const MOST_NAMES: usize = 200_000;
const MOST_TOTALS: usize = 20_000;
const FORGET_CONNECTION_MS: i64 = 120_000;
const FORGET_NAME_MS: i64 = 3_600_000;
/// After this many bytes from the device, its first message is long over.
const OPENING_BYTES: u64 = 20_000;
/// How long the bytes of a new connection wait for its name.
const WAIT_MS: i64 = 3_000;
/// Two copies of a packet arrive almost together.
const COPY_MS: i64 = 100;
const COPIES: usize = 1 << 16;

pub const UNKNOWN: &str = "Unknown";
pub const DNS: &str = "DNS";

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    client: (IpAddr, u16),
    server: (IpAddr, u16),
    protocol: u8,
}

struct Connection {
    device: IpAddr,
    label: Option<Recognized>,
    /// Gone once the name is known or cannot come any more.
    opening: Option<Box<Opening>>,
    is_counted: bool,
    started_at: i64,
    last_at: i64,
    sent: u64,
    /// Received and sent bytes that do not have a name yet.
    waiting: (u64, u64),
}

#[derive(Default)]
struct Total {
    connections: u32,
    received: u64,
    sent: u64,
}

/// A device looked up the address of a service.
pub struct Learned {
    pub device: IpAddr,
    pub server: IpAddr,
    pub label: Recognized,
}

pub struct Analyzer {
    /// Also wants to know the names.
    listener: Option<UnboundedSender<Learned>>,
    /// Networks of this computer. Private addresses always count as local.
    networks: Vec<IpNet>,
    connections: HashMap<Key, Connection>,
    /// What a device last looked up at this address.
    names: HashMap<(IpAddr, IpAddr), (Recognized, i64)>,
    /// The only IPv4 address of a network card, or `None` if it has several, as a router does.
    cards: HashMap<Mac, Option<IpAddr>>,
    copies: Vec<(u64, i64)>,
    totals: HashMap<(IpAddr, Recognized), Total>,
}

pub fn service(label: &str) -> Recognized {
    Recognized { label: label.into(), is_known: true }
}

pub fn unknown() -> Recognized {
    Recognized { label: UNKNOWN.into(), is_known: false }
}

/// Private addresses always count as local.
pub fn is_local(networks: &[IpNet], ip: IpAddr) -> bool {
    let is_private = match ip {
        IpAddr::V4(ip) => ip.is_private() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_unique_local() || ip.is_unicast_link_local(),
    };
    is_private || networks.iter().any(|network| network.contains(&ip))
}

/// What the protocol alone tells.
pub fn by_protocol(protocol: u8, port: u16) -> Option<Recognized> {
    let label = match (protocol, port) {
        (packet::GRE | packet::ESP, _)
        | (UDP, 500 | 1194 | 1701 | 4500 | 41641 | 51820)
        | (TCP, 1194 | 1723) => "VPN",
        (TCP | UDP, 53) => DNS,
        (TCP | UDP, 853) => "Encrypted DNS",
        (UDP, 123) => "Clock",
        (TCP | UDP, 22 | 3389 | 5900 | 5938) => "Remote access",
        _ => return None,
    };
    Some(service(label))
}

impl Analyzer {
    pub fn telling(self, listener: Option<UnboundedSender<Learned>>) -> Self {
        Self { listener, ..self }
    }

    pub fn new(networks: Vec<IpNet>) -> Self {
        Self {
            listener: None,
            networks,
            connections: HashMap::new(),
            names: HashMap::new(),
            cards: HashMap::new(),
            copies: vec![(0, i64::MIN / 2); COPIES],
            totals: HashMap::new(),
        }
    }

    fn is_local(&self, ip: IpAddr) -> bool {
        is_local(&self.networks, ip)
    }

    /// The device, and the server it talks to.
    fn sides<'a>(&self, from: &'a End, to: &'a End) -> (&'a End, &'a End) {
        let (is_from_local, is_to_local) = (self.is_local(from.ip), self.is_local(to.ip));
        let is_sent = if is_from_local == is_to_local {
            // Servers have the lower port. Equal ports are decided by address, the same way both times.
            (from.port, from.ip) > (to.port, to.ip)
        } else {
            is_from_local
        };
        if is_sent { (from, to) } else { (to, from) }
    }

    /// Devices have several IPv6 addresses, and change them. Their network card stays the same.
    fn device(&self, end: &End) -> IpAddr {
        match end.ip {
            IpAddr::V6(_) => self.cards.get(&end.mac).copied().flatten().unwrap_or(end.ip),
            IpAddr::V4(_) => end.ip,
        }
    }

    fn learn_card(&mut self, end: &End) {
        if end.ip.is_ipv4() && self.is_local(end.ip) && self.cards.len() < MOST_NAMES {
            let known = self.cards.entry(end.mac).or_insert(Some(end.ip));
            if *known != Some(end.ip) {
                *known = None;
            }
        }
    }

    fn is_copy(&mut self, fingerprint: u64, at: i64) -> bool {
        let place = &mut self.copies[fingerprint as usize % COPIES];
        let is_copy = place.0 == fingerprint && at - place.1 <= COPY_MS;
        *place = (fingerprint, at);
        is_copy
    }

    /// `length` is that of the whole frame, of which only the start may be there.
    pub fn frame(&mut self, frame: &[u8], length: usize, at: i64) {
        let Some(packet) = packet::parse(frame, length) else { return };
        let Packet { from, to, .. } = packet;
        let is_for_one = |ip: IpAddr| match ip {
            IpAddr::V4(ip) => !ip.is_multicast() && !ip.is_broadcast() && !ip.is_unspecified(),
            IpAddr::V6(ip) => !ip.is_multicast() && !ip.is_unspecified(),
        };
        // The lowest bit of the MAC marks a broadcast, also one to a part of the network.
        let is_broadcast = to.mac[0] & 1 == 1;
        if is_broadcast || !is_for_one(to.ip) || !is_for_one(from.ip) || self.is_copy(packet.fingerprint, at)
        {
            return;
        }
        // The copies themselves are not traffic of a device.
        if packet.protocol == UDP && matches!(to.port, super::tzsp::PORT | super::gateway::FLOW_PORT) {
            return;
        }
        self.learn_card(&from);
        let (client, server) = self.sides(&from, &to);
        let (client, server) = (*client, *server);
        let is_sent = client == from;
        if packet.protocol == UDP && from.port == 53 && !is_sent {
            self.learn_names(client, packet.payload, at);
        }
        let key = Key {
            client: (client.ip, client.port),
            server: (server.ip, server.port),
            protocol: packet.protocol,
        };
        self.count(key, self.device(&client), &packet, is_sent, at);
    }

    fn learn_names(&mut self, client: End, message: &[u8], at: i64) {
        let Some((name, addresses)) = packet::dns_answer(message) else { return };
        let Some(found) = recognize(&name) else { return };
        let device = self.device(&client);
        for address in addresses {
            if let Some(listener) = &self.listener {
                // Nobody listens after the end.
                let _ = listener.send(Learned { device, server: address, label: found.clone() });
            }
            if self.names.len() < MOST_NAMES {
                self.names.insert((device, address), (found.clone(), at));
            }
        }
    }

    fn count(&mut self, key: Key, device: IpAddr, packet: &Packet<'_>, is_sent: bool, at: i64) {
        let amount = if is_sent { (0, packet.length) } else { (packet.length, 0) };
        if self.connections.len() >= MOST_CONNECTIONS && !self.connections.contains_key(&key) {
            return self.add(device, unknown(), 0, amount);
        }
        let label = by_protocol(key.protocol, key.server.1)
            .or_else(|| self.is_local(key.server.0).then(|| service(LOCAL_NETWORK)));
        let connection = self.connections.entry(key).or_insert_with(|| Connection {
            opening: (label.is_none() && matches!(key.protocol, TCP | UDP)).then(Box::default),
            label,
            device,
            is_counted: false,
            started_at: at,
            last_at: at,
            sent: 0,
            waiting: (0, 0),
        });
        connection.last_at = at;
        connection.waiting.0 += amount.0;
        connection.waiting.1 += amount.1;
        connection.sent += amount.1;
        if is_sent && let Some(opening) = &mut connection.opening {
            let found = match key.protocol {
                // The first packet is empty, and the next one is the beginning.
                TCP if packet.is_start => Found::Incomplete,
                TCP => opening.tcp(packet.sequence, packet.payload),
                _ => opening.quic(packet.payload),
            };
            match found {
                Found::Name(name) => {
                    connection.label = recognize(&name);
                    connection.opening = None;
                }
                Found::Incomplete if connection.sent <= OPENING_BYTES => {}
                _ => connection.opening = None,
            }
        }
        // Without an opening, no better name can come.
        if connection.label.is_some() || connection.opening.is_none() {
            self.settle(key);
        }
    }

    /// Counts what waited, under the best name there is.
    fn settle(&mut self, key: Key) {
        let Some(connection) = self.connections.get_mut(&key) else { return };
        let device = connection.device;
        let label = connection
            .label
            .get_or_insert_with(|| {
                self.names.get(&(device, key.server.0)).map_or_else(unknown, |(found, _)| found.clone())
            })
            .clone();
        let is_new = !std::mem::replace(&mut connection.is_counted, true);
        let amount = std::mem::take(&mut connection.waiting);
        self.add(device, label, is_new.into(), amount);
    }

    fn add(&mut self, device: IpAddr, label: Recognized, connections: u32, (received, sent): (u64, u64)) {
        let mut key = (device, label);
        if self.totals.len() >= MOST_TOTALS && !self.totals.contains_key(&key) {
            key.1 = unknown();
        }
        let total = self.totals.entry(key).or_default();
        total.connections += connections;
        total.received += received;
        total.sent += sent;
    }

    /// Everything since the last time. Expects to be called about every second.
    pub fn take(&mut self, at: i64) -> Vec<Traffic> {
        let is_late = |connection: &Connection| {
            connection.label.is_none()
                && (at - connection.started_at > WAIT_MS || at - connection.last_at > WAIT_MS)
        };
        let late: Vec<Key> = self
            .connections
            .iter()
            .filter(|(_, connection)| is_late(connection))
            .map(|(key, _)| *key)
            .collect();
        for key in late {
            // What came is not enough, and keeping it would take too much memory. An empty one costs
            // nothing: browsers open connections that they use later.
            if let Some(connection) = self.connections.get_mut(&key)
                && connection.opening.as_ref().is_some_and(|opening| !opening.is_empty())
            {
                connection.opening = None;
            }
            self.settle(key);
        }
        self.connections.retain(|_, connection| at - connection.last_at < FORGET_CONNECTION_MS);
        self.names.retain(|_, (_, known_at)| at - *known_at < FORGET_NAME_MS);
        self.totals
            .drain()
            .map(|((client, label), total)| Traffic {
                at,
                client,
                label,
                connections: total.connections,
                rx_bytes: total.received,
                tx_bytes: total.sent,
            })
            .collect()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{
        super::hello::tests::{client_hello, record},
        *,
    };

    const NOW: i64 = 1_800_000_000_000;
    const PHONE: End = End {
        mac: [2, 0, 0, 0, 0, 20],
        ip: IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 5, 20)),
        port: 50_000,
    };
    const SERVER: End =
        End { mac: [2, 0, 0, 0, 0, 1], ip: IpAddr::V4(std::net::Ipv4Addr::new(203, 0, 113, 7)), port: 443 };

    fn end(end: End, ip: &str, port: u16) -> End {
        End { ip: ip.parse().unwrap(), port, ..end }
    }

    fn packet(from: End, to: End, protocol: u8, sequence: u32, content: &[u8]) -> Vec<u8> {
        let mut transport = [from.port.to_be_bytes(), to.port.to_be_bytes()].concat();
        if protocol == TCP {
            transport.extend(sequence.to_be_bytes());
            transport.extend([0, 0, 0, 0, 5 << 4, 0x10, 0, 0, 0, 0, 0, 0]);
        } else {
            transport.extend([0; 4]);
        }
        transport.extend(content);
        let mut frame = [to.mac, from.mac].concat();
        match (from.ip, to.ip) {
            (IpAddr::V4(source), IpAddr::V4(target)) => {
                frame.extend([0x08, 0, 0x45, 0]);
                frame.extend(u16::try_from(transport.len() + 20).unwrap().to_be_bytes());
                frame.extend([0, 0, 0, 0, 64, protocol, 0, 0]);
                frame.extend(source.octets());
                frame.extend(target.octets());
            }
            (IpAddr::V6(source), IpAddr::V6(target)) => {
                frame.extend([0x86, 0xDD, 0x60, 0, 0, 0]);
                frame.extend(u16::try_from(transport.len()).unwrap().to_be_bytes());
                frame.extend([protocol, 64]);
                frame.extend(source.octets());
                frame.extend(target.octets());
            }
            _ => panic!("mixed addresses"),
        }
        frame.extend(transport);
        frame
    }

    fn feed(analyzer: &mut Analyzer, frame: &[u8], at: i64) {
        analyzer.frame(frame, frame.len(), at);
    }

    /// Client, label, connections, received, sent.
    fn result(analyzer: &mut Analyzer, at: i64) -> Vec<(String, String, u32, u64, u64)> {
        let mut found: Vec<_> = analyzer
            .take(at)
            .into_iter()
            .map(|use_| {
                (use_.client.to_string(), use_.label.label, use_.connections, use_.rx_bytes, use_.tx_bytes)
            })
            .collect();
        found.sort();
        found
    }

    fn answer(name: &str, address: [u8; 4]) -> Vec<u8> {
        let mut message = vec![0, 1, 0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0];
        for label in name.split('.') {
            message.push(u8::try_from(label.len()).unwrap());
            message.extend(label.as_bytes());
        }
        message.extend([0, 0, 1, 0, 1, 0xC0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4]);
        message.extend(address);
        message
    }

    #[test]
    fn counts_both_directions_under_the_name_in_the_opening() {
        let mut analyzer = Analyzer::new(vec![]);
        let hello = record(&client_hello("rr1.googlevideo.com", 1800));
        feed(&mut analyzer, &packet(PHONE, SERVER, TCP, 100, &hello[..1000]), NOW);
        assert!(analyzer.take(NOW).is_empty());
        feed(&mut analyzer, &packet(PHONE, SERVER, TCP, 1100, &hello[1000..]), NOW + 1);
        feed(&mut analyzer, &packet(SERVER, PHONE, TCP, 1, &[5; 1400]), NOW + 2);
        let sent = hello.len() as u64 + 80;
        assert_eq!(result(&mut analyzer, NOW), [("192.168.5.20".into(), "YouTube".into(), 1, 1440, sent)]);
        feed(&mut analyzer, &packet(SERVER, PHONE, TCP, 1401, &[5; 1400]), NOW + 3);
        assert_eq!(result(&mut analyzer, NOW), [("192.168.5.20".into(), "YouTube".into(), 0, 1440, 0)]);
    }

    #[test]
    fn a_looked_up_name_helps_when_the_opening_has_none() {
        let mut analyzer = Analyzer::new(vec![]);
        let router = end(SERVER, "192.168.5.1", 53);
        feed(
            &mut analyzer,
            &packet(
                router,
                end(PHONE, "192.168.5.20", 40_000),
                UDP,
                0,
                &answer("v1.tiktokcdn.com", [203, 0, 113, 7]),
            ),
            NOW,
        );
        feed(&mut analyzer, &packet(SERVER, PHONE, TCP, 9, &[5; 100]), NOW);
        feed(&mut analyzer, &packet(SERVER, end(PHONE, "192.168.5.21", 50_000), TCP, 9, &[5; 100]), NOW);
        let found = result(&mut analyzer, NOW + WAIT_MS + 1);
        let labels: Vec<_> =
            found.iter().map(|(client, label, ..)| (client.as_str(), label.as_str())).collect();
        // Another device did not look it up, so its use stays unknown.
        assert_eq!(labels, [("192.168.5.20", "DNS"), ("192.168.5.20", "TikTok"), ("192.168.5.21", UNKNOWN)]);
    }

    #[test]
    fn a_mirror_that_copies_twice_does_not_count_twice() {
        let mut analyzer = Analyzer::new(vec![]);
        let frame = packet(SERVER, PHONE, TCP, 9, &[5; 1000]);
        feed(&mut analyzer, &frame, NOW);
        feed(&mut analyzer, &frame, NOW + 1);
        let mut routed = frame.clone();
        routed[14 + 8] -= 1;
        routed[14 + 10] = 7;
        feed(&mut analyzer, &routed, NOW + 2);
        assert_eq!(result(&mut analyzer, NOW + WAIT_MS + 1)[0].3, 1040);
    }

    #[test]
    fn a_device_is_one_device_with_all_its_addresses() {
        let mut analyzer = Analyzer::new(vec![]);
        feed(&mut analyzer, &packet(PHONE, SERVER, UDP, 0, b"x"), NOW);
        let server = end(SERVER, "2001:db8:f::1", 443);
        for address in ["2001:db8::a", "2001:db8::b"] {
            feed(&mut analyzer, &packet(end(PHONE, address, 50_000), server, UDP, 0, b"y"), NOW);
        }
        let found = result(&mut analyzer, NOW + WAIT_MS + 1);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].0.as_str(), found[0].2), ("192.168.5.20", 3));
    }

    #[test]
    fn local_traffic_vpns_and_broadcasts() {
        let mut analyzer = Analyzer::new(vec!["203.0.113.0/24".parse().unwrap()]);
        feed(&mut analyzer, &packet(PHONE, end(SERVER, "192.168.5.9", 445), TCP, 1, &[1; 10]), NOW);
        feed(&mut analyzer, &packet(PHONE, end(SERVER, "198.51.100.1", 51_820), UDP, 1, &[1; 10]), NOW);
        feed(&mut analyzer, &packet(PHONE, SERVER, TCP, 1, &[1; 10]), NOW);
        feed(&mut analyzer, &packet(PHONE, end(SERVER, "224.0.0.251", 5353), UDP, 1, &[1; 10]), NOW);
        let everyone = End { mac: [255; 6], ..end(SERVER, "192.168.5.255", 137) };
        feed(&mut analyzer, &packet(PHONE, everyone, UDP, 1, &[1; 10]), NOW);
        let found = result(&mut analyzer, NOW);
        let labels: Vec<_> =
            found.iter().map(|(_, label, connections, ..)| (label.as_str(), *connections)).collect();
        assert_eq!(labels, [("Local network", 2), ("VPN", 1)]);
    }

    #[test]
    fn damaged_frames_do_no_harm() {
        let whole = packet(PHONE, SERVER, UDP, 0, &answer("www.example.com", [203, 0, 113, 7]));
        let mut analyzer = Analyzer::new(vec![]);
        for length in 0..whole.len() {
            feed(&mut analyzer, &whole[..length], NOW);
            for value in [0, 0x7F, 0xFF] {
                let mut damaged = whole.clone();
                damaged[length] = value;
                feed(&mut analyzer, &damaged, NOW);
                packet::dns_answer(&damaged[42..]);
            }
        }
        analyzer.take(NOW + 1);
    }

    #[test]
    fn old_connections_are_forgotten() {
        let mut analyzer = Analyzer::new(vec![]);
        feed(&mut analyzer, &packet(PHONE, SERVER, UDP, 0, b"x"), NOW);
        analyzer.take(NOW + FORGET_CONNECTION_MS);
        assert!(analyzer.connections.is_empty());
    }
}
