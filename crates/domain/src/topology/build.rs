use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    net::Ipv4Addr,
};

use super::{
    Confidence, ConnectionType, EvidenceMethod, Fact, LinkEvidence, NodeKind, Observer, RemoteDevice,
    TopologyEdge, TopologyInput, TopologyMap, TopologyNode,
    names::{RouterPlaces, name_by_role},
};
use crate::device::{Device, DeviceCategory};

const INTERNET: &str = "internet";
const SEGMENT: &str = "segment";

/// A port of a device, with the stations learned there.
type Port = (i64, String);

pub fn build(input: TopologyInput) -> TopologyMap {
    let mut map = Builder::new(&input);
    map.add_neighbors();
    map.add_wifi();
    map.add_switch_ports();
    map.add_manual_links();
    map.add_route_to_internet();
    map.add_devices_behind_routers();
    map.add_segment();
    map.finish()
}

struct Builder<'a> {
    input: &'a TopologyInput,
    by_mac: HashMap<String, i64>,
    by_ip: HashMap<Ipv4Addr, i64>,
    nodes: BTreeMap<String, TopologyNode>,
    edges: BTreeMap<(String, String), TopologyEdge>,
    /// What LLDP or CDP says is connected to a port.
    neighbor_ports: BTreeMap<Port, String>,
    routers: RouterPlaces,
    notes: Vec<String>,
    path: Vec<Ipv4Addr>,
}

fn device_node(id: i64) -> String {
    format!("device:{id}")
}

/// Carrier-grade NAT (RFC 6598): private to the provider, not to this site.
fn is_provider_nat(ip: Ipv4Addr) -> bool {
    ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64
}

fn is_inside(ip: Ipv4Addr) -> bool {
    ip.is_private() || is_provider_nat(ip)
}

/// Access points use addresses that differ slightly for every radio and network name.
fn is_similar_mac(a: &str, b: &str) -> bool {
    let digits = |mac: &str| u64::from_str_radix(&mac.replace(':', ""), 16).ok();
    // Ignores the "locally administered" bit and the last four bits.
    const MASK: u64 = !(0x0200_0000_0000 | 0xf);
    matches!((digits(a), digits(b)), (Some(a), Some(b)) if a & MASK == b & MASK)
}

impl<'a> Builder<'a> {
    fn new(input: &'a TopologyInput) -> Self {
        let mut by_mac = HashMap::new();
        let mut by_ip = HashMap::new();
        for device in &input.devices {
            by_mac.extend(device.macs.iter().map(|mac| (mac.clone(), device.id)));
            by_ip.extend(device.ips.iter().map(|ip| (*ip, device.id)));
        }
        let known: HashSet<i64> = input.devices.iter().map(|device| device.id).collect();
        for observation in &input.observations {
            if let Fact::Identity { device_id, macs, ips, .. } = &observation.fact
                && known.contains(device_id)
            {
                for mac in macs {
                    by_mac.entry(mac.clone()).or_insert(*device_id);
                }
                for ip in ips {
                    by_ip.entry(*ip).or_insert(*device_id);
                }
            }
        }
        let nodes = input
            .devices
            .iter()
            .map(|device| {
                let ip = device.ips.first().map(ToString::to_string);
                let stated = input.observations.iter().find_map(|observation| match &observation.fact {
                    Fact::Identity { device_id, name, .. } if *device_id == device.id => name.clone(),
                    _ => None,
                });
                let label = device.custom_name.clone().or_else(|| device.hostname.clone()).or(stated).or(ip);
                let node = TopologyNode {
                    id: device_node(device.id),
                    kind: NodeKind::Device,
                    label: label.unwrap_or_else(|| "Unknown device".into()),
                    device: Some(device.clone()),
                    category: device.category,
                    position: None,
                };
                (node.id.clone(), node)
            })
            .collect();
        Self {
            input,
            by_mac,
            by_ip,
            nodes,
            edges: BTreeMap::new(),
            neighbor_ports: BTreeMap::new(),
            routers: RouterPlaces::default(),
            notes: vec![],
            path: vec![],
        }
    }

    fn device(&self, id: i64) -> Option<&'a Device> {
        self.input.devices.iter().find(|device| device.id == id)
    }

    fn this_computer(&self) -> Option<i64> {
        self.input.devices.iter().find(|device| device.is_this_computer).map(|device| device.id)
    }

    fn add_node(&mut self, id: &str, kind: NodeKind, label: impl Into<String>, category: DeviceCategory) {
        self.nodes.entry(id.to_owned()).or_insert_with(|| TopologyNode {
            id: id.to_owned(),
            kind,
            label: label.into(),
            device: None,
            category,
            position: None,
        });
    }

    /// Adds a link, or more evidence to a link that is already there.
    fn connect(
        &mut self,
        (a, port_a): (&str, Option<&str>),
        (b, port_b): (&str, Option<&str>),
        connection: ConnectionType,
        confidence: Confidence,
        evidence: LinkEvidence,
    ) {
        if a == b {
            return;
        }
        let key = (a.min(b).to_owned(), a.max(b).to_owned());
        let edge = self.edges.entry(key).or_insert_with(|| TopologyEdge {
            id: format!("{a}|{b}"),
            source: a.to_owned(),
            target: b.to_owned(),
            connection,
            is_physical: connection.is_physical(),
            confidence,
            is_manual: evidence.method == EvidenceMethod::User,
            is_stale: false,
            has_conflict: false,
            source_port: None,
            target_port: None,
            evidence: vec![],
            first_seen_at: evidence.observed_at,
            last_verified_at: evidence.observed_at,
        });
        let is_independent = !edge.evidence.is_empty()
            && evidence.method != EvidenceMethod::User
            && edge.evidence.iter().all(|known| known.method != evidence.method);
        edge.confidence = edge.confidence.max(confidence);
        if is_independent {
            edge.confidence = edge.confidence.max(Confidence::Strong);
        }
        if evidence.method != EvidenceMethod::User {
            edge.is_manual = false;
        }
        let (source_port, target_port) = if edge.source == a { (port_a, port_b) } else { (port_b, port_a) };
        for (known, new) in [(&mut edge.source_port, source_port), (&mut edge.target_port, target_port)] {
            if known.is_none() {
                *known = new.map(str::to_owned);
            }
        }
        edge.last_verified_at = edge.last_verified_at.max(evidence.observed_at);
        if !edge.evidence.contains(&evidence) {
            edge.evidence.push(evidence);
        }
    }

    fn remote_node(&mut self, remote: &RemoteDevice) -> Option<String> {
        let known = remote.mac.as_ref().and_then(|mac| self.by_mac.get(mac));
        if let Some(id) = known.or_else(|| remote.ip.as_ref().and_then(|ip| self.by_ip.get(ip))) {
            return Some(device_node(*id));
        }
        let identity =
            remote.mac.clone().or_else(|| remote.name.clone()).or(remote.ip.map(|ip| ip.to_string()))?;
        let id = format!("neighbor:{identity}");
        let label = remote.name.clone().unwrap_or(identity);
        self.add_node(&id, NodeKind::UnknownDevice, label, remote.category);
        Some(id)
    }

    fn add_neighbors(&mut self) {
        for observation in &self.input.observations {
            let Fact::Neighbor { observer, method, local_port, remote } = &observation.fact else { continue };
            let observer_id = match observer {
                Observer::ThisComputer => self.this_computer(),
                Observer::Device(id) => Some(*id).filter(|id| self.device(*id).is_some()),
            };
            let Some(observer_id) = observer_id else { continue };
            let Some(neighbor) = self.remote_node(remote) else { continue };
            if let Some(port) = local_port {
                self.neighbor_ports.insert((observer_id, port.clone()), neighbor.clone());
            }
            let protocol = if *method == EvidenceMethod::SnmpCdp { "CDP" } else { "LLDP" };
            let at = local_port.as_ref().map(|port| format!(" on port {port}")).unwrap_or_default();
            let name = remote.name.as_deref().or(remote.mac.as_deref()).unwrap_or("a neighbor");
            let evidence = LinkEvidence {
                method: *method,
                text: format!("{} sees {name}{at} ({protocol})", self.nodes[&device_node(observer_id)].label),
                observed_at: observation.observed_at,
            };
            self.connect(
                (&device_node(observer_id), local_port.as_deref()),
                (&neighbor, remote.port.as_deref()),
                ConnectionType::Ethernet,
                Confidence::Confirmed,
                evidence,
            );
        }
    }

    fn add_wifi(&mut self) {
        let Some(computer) = self.this_computer() else { return };
        for observation in &self.input.observations {
            let Fact::Wifi { bssid, ssid } = &observation.fact else { continue };
            let exact = self.by_mac.get(bssid).copied();
            let similar = || {
                let mut macs: Vec<_> =
                    self.by_mac.iter().filter(|(mac, _)| is_similar_mac(mac, bssid)).collect();
                macs.sort();
                macs.iter().map(|(_, id)| **id).find(|id| *id != computer)
            };
            let network = ssid.as_deref().map(|ssid| format!(" \"{ssid}\"")).unwrap_or_default();
            let (node, confidence, text) = if let Some(id) = exact {
                let text =
                    format!("Connected to WiFi{network}; the access point has this device's MAC address");
                (device_node(id), Confidence::Strong, text)
            } else if let Some(id) = similar() {
                let text =
                    format!("Connected to WiFi{network}; the access point {bssid} has a similar MAC address");
                (device_node(id), Confidence::Weak, text)
            } else {
                let id = format!("bssid:{bssid}");
                self.add_node(
                    &id,
                    NodeKind::UnknownDevice,
                    format!("Access point{network}"),
                    DeviceCategory::AccessPoint,
                );
                (id, Confidence::Strong, format!("Connected to WiFi{network} through {bssid}"))
            };
            let evidence = LinkEvidence {
                method: EvidenceMethod::WifiAssoc,
                text,
                observed_at: observation.observed_at,
            };
            self.connect(
                (&device_node(computer), None),
                (&node, None),
                ConnectionType::Wireless,
                confidence,
                evidence,
            );
        }
    }

    /// Places stations by the forwarding tables of switches.
    fn add_switch_ports(&mut self) {
        let mut tables: BTreeMap<Port, (BTreeSet<String>, i64)> = BTreeMap::new();
        for observation in &self.input.observations {
            if let Fact::PortMacs { device_id, port, macs } = &observation.fact
                && self.device(*device_id).is_some()
            {
                // A device's own addresses say nothing about its neighbors.
                let others = macs.iter().filter(|mac| self.by_mac.get(*mac) != Some(device_id)).cloned();
                let entry = tables.entry((*device_id, port.clone())).or_default();
                entry.0.extend(others);
                entry.1 = entry.1.max(observation.observed_at);
            }
        }
        tables.retain(|_, (macs, _)| !macs.is_empty());
        let trunks = self.link_switches(&tables);

        // A station is closest to the port that learned the fewest addresses.
        let mut closest: BTreeMap<&String, (usize, Vec<&Port>)> = BTreeMap::new();
        for (port, (macs, _)) in &tables {
            if trunks.contains(port) {
                continue;
            }
            for mac in macs {
                let best = closest.entry(mac).or_insert((usize::MAX, vec![]));
                if macs.len() < best.0 {
                    *best = (macs.len(), vec![port]);
                } else if macs.len() == best.0 {
                    best.1.push(port);
                }
            }
        }
        for (port, (macs, observed_at)) in &tables {
            let mine: Vec<&String> = macs
                .iter()
                .filter(|mac| closest.get(mac).is_some_and(|(_, ports)| ports.contains(&port)))
                .collect();
            if mine.is_empty() {
                continue;
            }
            let switch = device_node(port.0);
            let switch_name = self.nodes[&switch].label.clone();
            let evidence = |text: String| LinkEvidence {
                method: EvidenceMethod::SnmpFdb,
                text,
                observed_at: *observed_at,
            };
            if let Some(neighbor) = self.neighbor_ports.get(port).cloned() {
                let neighbor_reports = tables.keys().any(|(id, _)| device_node(*id) == neighbor);
                for mac in mine {
                    let station = self.station(mac);
                    if neighbor_reports || self.has_confirmed_link(&station) {
                        continue;
                    }
                    let text = format!("{switch_name} sees {mac} on port {}, behind this device", port.1);
                    let (from, to) = ((neighbor.as_str(), None), (station.as_str(), None));
                    self.connect(from, to, ConnectionType::Unknown, Confidence::Weak, evidence(text));
                }
            } else if macs.len() == 1 {
                let station = self.station(mine[0]);
                if self.has_confirmed_link(&station) {
                    continue;
                }
                let text = format!("{switch_name} sees only this device on port {}", port.1);
                let (from, to) = ((switch.as_str(), Some(port.1.as_str())), (station.as_str(), None));
                self.connect(from, to, ConnectionType::Ethernet, Confidence::Strong, evidence(text));
                if closest[mine[0]].1.len() > 1 {
                    self.mark_conflict(&switch, &station);
                }
            } else {
                let hidden = format!("port:{}:{}", port.0, port.1);
                let label = format!("Unknown device on {switch_name} port {}", port.1);
                self.add_node(&hidden, NodeKind::UnknownDevice, label, DeviceCategory::Unknown);
                let text = format!(
                    "{switch_name} sees {} devices on port {}, so a switch or access point is probably there",
                    macs.len(),
                    port.1
                );
                let (from, to) = ((switch.as_str(), Some(port.1.as_str())), (hidden.as_str(), None));
                self.connect(from, to, ConnectionType::Unknown, Confidence::Weak, evidence(text));
                for mac in mine {
                    let station = self.station(mac);
                    if self.has_confirmed_link(&station) {
                        continue;
                    }
                    let text = format!("{switch_name} sees {mac} on port {}, among others", port.1);
                    let (from, to) = ((hidden.as_str(), None), (station.as_str(), None));
                    self.connect(from, to, ConnectionType::Unknown, Confidence::Weak, evidence(text));
                }
            }
        }
    }

    /// Links two switches that see each other, with nothing unexplained in between. Returns the ports
    /// used for that.
    fn link_switches(&mut self, tables: &BTreeMap<Port, (BTreeSet<String>, i64)>) -> BTreeSet<Port> {
        let sees =
            |macs: &BTreeSet<String>, id: i64| macs.iter().any(|mac| self.by_mac.get(mac) == Some(&id));
        let mut links = vec![];
        for (port_a, (macs_a, seen_a)) in tables {
            for (port_b, (macs_b, seen_b)) in tables {
                if port_a.0 >= port_b.0 || !sees(macs_a, port_b.0) || !sees(macs_b, port_a.0) {
                    continue;
                }
                // Everything seen in both directions would sit between the two switches.
                if macs_a.is_disjoint(macs_b) {
                    links.push((port_a.clone(), port_b.clone(), *seen_a.min(seen_b)));
                }
            }
        }
        let mut used = BTreeSet::new();
        for (a, b, observed_at) in links {
            if !self.neighbor_ports.contains_key(&a) && !self.neighbor_ports.contains_key(&b) {
                let evidence = LinkEvidence {
                    method: EvidenceMethod::SnmpFdb,
                    text: format!("Both switches see each other, on ports {} and {}", a.1, b.1),
                    observed_at,
                };
                self.connect(
                    (&device_node(a.0), Some(&a.1)),
                    (&device_node(b.0), Some(&b.1)),
                    ConnectionType::Ethernet,
                    Confidence::Strong,
                    evidence,
                );
            }
            used.extend([a, b]);
        }
        used
    }

    fn station(&mut self, mac: &str) -> String {
        if let Some(id) = self.by_mac.get(mac) {
            return device_node(*id);
        }
        let id = format!("neighbor:{mac}");
        self.add_node(&id, NodeKind::UnknownDevice, mac, DeviceCategory::Unknown);
        id
    }

    fn has_confirmed_link(&self, node: &str) -> bool {
        self.edges.values().any(|edge| {
            edge.confidence == Confidence::Confirmed && (edge.source == node || edge.target == node)
        })
    }

    fn mark_conflict(&mut self, a: &str, b: &str) {
        if let Some(edge) = self.edges.get_mut(&(a.min(b).to_owned(), a.max(b).to_owned())) {
            edge.has_conflict = true;
        }
    }

    fn add_manual_links(&mut self) {
        for observation in &self.input.observations {
            let Fact::Link { a, b, connection } = observation.fact else { continue };
            if self.device(a).is_none() || self.device(b).is_none() {
                continue;
            }
            let evidence = LinkEvidence {
                method: EvidenceMethod::User,
                text: "Added by you".into(),
                observed_at: observation.observed_at,
            };
            let (a, b) = (device_node(a), device_node(b));
            self.connect((&a, None), (&b, None), connection, Confidence::Weak, evidence);
        }
    }

    fn router(&mut self, ip: Ipv4Addr) -> String {
        if let Some(id) = self.by_ip.get(&ip) {
            return device_node(*id);
        }
        let id = format!("hop:{ip}");
        self.add_node(&id, NodeKind::UnknownDevice, ip.to_string(), DeviceCategory::Router);
        id
    }

    fn add_route_to_internet(&mut self) {
        let Some(gateway_ip) = self.input.gateway else { return };
        self.add_node(INTERNET, NodeKind::Internet, "Internet", DeviceCategory::Unknown);
        let gateway = self.router(gateway_ip);
        self.path.push(gateway_ip);
        let route = LinkEvidence {
            method: EvidenceMethod::Route,
            text: format!("This computer sends Internet traffic to {gateway_ip}"),
            observed_at: self.input.gateway_seen_at,
        };
        let trace = self.input.observations.iter().rev().find_map(|observation| match &observation.fact {
            Fact::Trace { hops } => Some((hops, observation.observed_at)),
            _ => None,
        });
        // The first hop is the gateway, whichever of its addresses answered.
        let beyond: Vec<Option<Ipv4Addr>> =
            trace.map(|(hops, _)| hops.iter().skip(1).copied().collect()).unwrap_or_default();
        let Some((_, traced_at)) = trace.filter(|_| beyond.iter().any(Option::is_some)) else {
            let (from, to) = ((INTERNET, None), (gateway.as_str(), None));
            self.connect(from, to, ConnectionType::L3Gateway, Confidence::Weak, route);
            self.routers.places.insert(gateway, 1);
            return;
        };

        let first = trace.and_then(|(hops, _)| hops.first().copied().flatten());
        let (own, is_proven) = self.own_routers(gateway_ip, first, &beyond);
        self.routers.has_main = is_proven;
        self.path.extend(beyond[..own].iter().flatten());
        self.routers.places.insert(gateway.clone(), own + 1);
        let mut previous = gateway.clone();
        let mut hidden = 0;
        for (index, hop) in beyond[..own].iter().enumerate() {
            let Some(ip) = *hop else {
                hidden += 1;
                continue;
            };
            let node = self.router(ip);
            self.routers.places.insert(node.clone(), own - index);
            let text = match hidden {
                0 => format!("{ip} answered as the next router on the way to the Internet"),
                _ => format!("{ip} answered after {hidden} router(s) that stayed silent"),
            };
            let confidence = if hidden == 0 { Confidence::Strong } else { Confidence::Weak };
            let evidence = LinkEvidence { method: EvidenceMethod::Traceroute, text, observed_at: traced_at };
            self.connect((&node, None), (&previous, None), ConnectionType::L3Hop, confidence, evidence);
            if previous == gateway {
                self.notes.push(if is_proven {
                    format!("Your gateway is connected to another router, {ip}. Devices connected to that one are in another network (double NAT).")
                } else {
                    format!("Your gateway is connected to another router, {ip}. That is normally the main router. Devices connected to it are in another network, and this may be double NAT.")
                });
            }
            hidden = 0;
            previous = node;
        }

        // Everything after the own routers is part of "the Internet" from here.
        let outside = &beyond[own..];
        let silent = outside.iter().take_while(|hop| hop.is_none()).count() + hidden;
        let private: Vec<String> =
            outside.iter().flatten().filter(|ip| is_inside(**ip)).map(ToString::to_string).collect();
        let next = outside.iter().flatten().next();
        let text = match next {
            Some(ip) if silent == 0 => format!("{ip} answered as the next router, outside your network"),
            Some(ip) => format!("{ip} answered after {silent} router(s) that stayed silent"),
            None => "The last router that answered on the way to the Internet".into(),
        };
        let is_certain = next.is_some() && (silent == 0 || is_proven);
        let confidence = if is_certain { Confidence::Strong } else { Confidence::Weak };
        let (from, to) = ((INTERNET, None), (previous.as_str(), None));
        let evidence = LinkEvidence { method: EvidenceMethod::Traceroute, text, observed_at: traced_at };
        self.connect(from, to, ConnectionType::L3Gateway, confidence, evidence);
        let mut details = vec![];
        if is_proven {
            details.push((
                EvidenceMethod::Traceroute,
                "Connects to the provider with PPPoE: packets larger than 1492 bytes do not pass".to_owned(),
            ));
        }
        if !private.is_empty() {
            let owner = if is_proven { "belong" } else { "normally belong" };
            details.push((
                EvidenceMethod::Traceroute,
                format!("Further routers {owner} to the provider: {}", private.join(", ")),
            ));
        }
        if previous == gateway {
            details.push((route.method, route.text));
        }
        // These do not raise the confidence: they come from the same trace.
        if let Some(edge) = self.edge_mut(INTERNET, &previous) {
            edge.evidence.extend(details.into_iter().map(|(method, text)| LinkEvidence {
                method,
                text,
                observed_at: traced_at,
            }));
        }
        if !is_proven && !private.is_empty() && own > 0 {
            self.notes.push(format!(
                "Routers after that are not shown, because they normally belong to the provider: {}. If one is yours, scan its network.",
                private.join(", ")
            ));
        }
    }

    /// How many of the routers after the gateway belong to this site, and whether that is proven.
    fn own_routers(
        &self,
        gateway: Ipv4Addr,
        first: Option<Ipv4Addr>,
        beyond: &[Option<Ipv4Addr>],
    ) -> (usize, bool) {
        let dialing = self.input.observations.iter().rev().find_map(|observation| match observation.fact {
            Fact::DialsProvider { router } => Some(router),
            _ => None,
        });
        let position = |ip: Ipv4Addr| beyond.iter().position(|hop| *hop == Some(ip)).map(|index| index + 1);
        let proven =
            dialing.and_then(|ip| if ip == gateway || Some(ip) == first { Some(0) } else { position(ip) });
        if let Some(own) = proven {
            return (own, true);
        }
        // Without proof, the next router is probably the main one. Later ones count when the user
        // scanned their network, which makes them known devices.
        let inside = beyond.iter().take_while(|hop| hop.is_none_or(|ip| ip.is_private())).count();
        let nearest = beyond[..inside].iter().position(Option::is_some).map_or(0, |index| index + 1);
        let scanned = beyond[..inside]
            .iter()
            .rposition(|hop| hop.is_some_and(|ip| self.by_ip.contains_key(&ip)))
            .map_or(0, |index| index + 1);
        (nearest.max(scanned), false)
    }

    fn edge_mut(&mut self, a: &str, b: &str) -> Option<&mut TopologyEdge> {
        let key = if a < b { (a, b) } else { (b, a) };
        self.edges.get_mut(&(key.0.to_owned(), key.1.to_owned()))
    }

    /// Places devices of other networks at the router in front of them.
    fn add_devices_behind_routers(&mut self) {
        for observation in &self.input.observations {
            let Fact::Behind { device_id, router, is_router } = observation.fact else { continue };
            if !self.input.devices.iter().any(|device| device.id == device_id) {
                continue;
            }
            let (node, router_node) = (device_node(device_id), self.router(router));
            let is_linked = self.edges.values().any(|edge| {
                (edge.source == node && edge.target == router_node)
                    || (edge.source == router_node && edge.target == node)
            });
            if node == router_node || is_linked {
                continue;
            }
            let evidence = LinkEvidence {
                method: EvidenceMethod::Traceroute,
                text: if is_router {
                    format!(
                        "Answers a ping without going past {router}, so it is another address of that router"
                    )
                } else {
                    format!("Answers a ping exactly one step after the router {router}")
                },
                observed_at: observation.observed_at,
            };
            let kind = ConnectionType::L3Hop;
            self.connect((&router_node, None), (&node, None), kind, Confidence::Strong, evidence);
        }
    }

    /// Ties together what is in the same local network without a known physical path. The lines go to
    /// the router of the network. Only without a router, a node for the network itself is needed.
    fn add_segment(&mut self) {
        let Some(network) = self.input.network else { return };
        let members: Vec<&Device> = self
            .input
            .devices
            .iter()
            .filter(|device| !device.macs.is_empty() && device.ips.iter().any(|ip| network.contains(ip)))
            .collect();
        let gateway = self.input.gateway.and_then(|ip| self.by_ip.get(&ip).copied());
        let reporting: HashSet<i64> = self
            .input
            .observations
            .iter()
            .filter_map(|observation| match &observation.fact {
                Fact::PortMacs { device_id, .. } | Fact::Identity { device_id, .. } => Some(*device_id),
                _ => None,
            })
            .collect();

        // Physically linked devices share one line to the segment, drawn from the most central one.
        let groups = self.physical_groups();
        let mut ties: BTreeMap<String, (u8, &Device)> = BTreeMap::new();
        for device in members {
            let node = device_node(device.id);
            let group = groups.get(&node).cloned().unwrap_or(node);
            let rank = match device {
                _ if gateway == Some(device.id) => 0,
                _ if reporting.contains(&device.id) => 1,
                _ if device.category == DeviceCategory::AccessPoint => 2,
                _ => 3,
            };
            let best = ties.entry(group).or_insert((rank, device));
            if (rank, device.id) < (best.0, best.1.id) {
                *best = (rank, device);
            }
        }
        let hub = match self.input.gateway.filter(|ip| network.contains(ip)) {
            Some(ip) => {
                let router = self.router(ip);
                ties.remove(groups.get(&router).unwrap_or(&router));
                router
            }
            None if ties.len() < 2 => return,
            None => {
                let label = format!("Local network {network}");
                self.add_node(SEGMENT, NodeKind::Segment, label, DeviceCategory::Unknown);
                SEGMENT.to_owned()
            }
        };
        for (_, device) in ties.into_values() {
            // A computer on WiFi joins the network through its access point, not by itself.
            let access_point = (device.is_this_computer)
                .then(|| {
                    self.edges.values().find(|edge| edge.connection == ConnectionType::Wireless).map(|edge| {
                        if edge.source == device_node(device.id) {
                            edge.target.clone()
                        } else {
                            edge.source.clone()
                        }
                    })
                })
                .flatten();
            let (node, confidence, text) = match access_point {
                Some(node) => (
                    node,
                    Confidence::Weak,
                    format!("This computer reaches {network} through this access point"),
                ),
                None if device.is_this_computer => (
                    device_node(device.id),
                    Confidence::Strong,
                    format!("This computer has an address in {network}"),
                ),
                None => (
                    device_node(device.id),
                    Confidence::Strong,
                    format!("Answers ARP directly in {network}. The physical path is not known"),
                ),
            };
            let evidence =
                LinkEvidence { method: EvidenceMethod::Arp, text, observed_at: device.last_seen_at };
            // The way to the Internet may already connect the two.
            if self.edge_mut(&hub, &node).is_none() {
                let (from, to) = ((hub.as_str(), None), (node.as_str(), None));
                self.connect(from, to, ConnectionType::L2Membership, confidence, evidence);
            }
        }
    }

    /// Maps every physically linked node to a name for its group.
    fn physical_groups(&self) -> HashMap<String, String> {
        let mut neighbors: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for edge in self.edges.values().filter(|edge| edge.is_physical) {
            neighbors.entry(&edge.source).or_default().push(&edge.target);
            neighbors.entry(&edge.target).or_default().push(&edge.source);
        }
        let mut groups: HashMap<String, String> = HashMap::new();
        for start in neighbors.keys() {
            let mut open = vec![*start];
            while let Some(node) = open.pop() {
                if groups.contains_key(node) {
                    continue;
                }
                groups.insert(node.to_owned(), (*start).to_owned());
                open.extend(&neighbors[node]);
            }
        }
        groups
    }

    fn finish(mut self) -> TopologyMap {
        for edge in self.edges.values_mut() {
            if edge.has_conflict {
                edge.confidence = edge.confidence.lowered();
            }
            // What the user drew does not expire.
            let is_old = self.input.now.saturating_sub(edge.last_verified_at) > self.input.stale_after_ms;
            if is_old && !edge.is_manual {
                edge.is_stale = true;
                edge.confidence = edge.confidence.lowered();
            }
        }
        let has_physical_source = self
            .input
            .observations
            .iter()
            .any(|observation| matches!(observation.fact, Fact::Neighbor { .. } | Fact::PortMacs { .. }));
        if !has_physical_source
            && self.edges.values().any(|edge| edge.connection == ConnectionType::L2Membership)
        {
            self.notes.push(
                "Gray lines show which network a device is in. No device reported its cabling (LLDP or SNMP), so a switch or access point in between is not known."
                    .into(),
            );
        }
        let aliases = self
            .input
            .observations
            .iter()
            .filter_map(|observation| match observation.fact {
                Fact::Behind { device_id, is_router: true, .. } => Some(device_node(device_id)),
                _ => None,
            })
            .collect();
        name_by_role(&mut self.nodes, &self.routers, &aliases);
        TopologyMap {
            nodes: self.nodes.into_values().collect(),
            edges: self.edges.into_values().collect(),
            notes: self.notes,
            routers: self.path,
        }
    }
}
