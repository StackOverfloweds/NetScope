#![allow(clippy::unwrap_used)]

use super::*;
use crate::device::DeviceStatus;

const NOW: i64 = 1_000_000;

fn device(id: i64, category: DeviceCategory) -> Device {
    Device {
        id,
        network_id: 1,
        custom_name: None,
        hostname: Some(format!("host{id}")),
        hostname_source: None,
        vendor: None,
        category,
        category_is_manual: false,
        detected_category: category,
        category_score: 0,
        category_evidence: vec![],
        os_name: None,
        os_evidence: None,
        status: DeviceStatus::Online,
        is_this_computer: id == 2,
        last_rtt_us: None,
        first_seen_at: NOW,
        last_seen_at: NOW,
        ips: vec![Ipv4Addr::new(192, 168, 1, u8::try_from(id).unwrap())],
        macs: vec![mac(id)],
        has_randomized_mac: false,
        open_ports: vec![],
    }
}

fn mac(id: i64) -> String {
    format!("00:00:5e:00:{id:02x}:00")
}

/// Device 1 is the gateway and device 2 is this computer.
fn map(devices: std::ops::RangeInclusive<i64>, facts: Vec<Fact>) -> TopologyMap {
    build(input(devices, facts))
}

fn input(devices: std::ops::RangeInclusive<i64>, facts: Vec<Fact>) -> TopologyInput {
    let category = |id| if id == 1 { DeviceCategory::Gateway } else { DeviceCategory::Unknown };
    TopologyInput {
        network: Some("192.168.1.0/24".parse().unwrap()),
        gateway: Some(Ipv4Addr::new(192, 168, 1, 1)),
        gateway_seen_at: NOW,
        devices: devices.map(|id| device(id, category(id))).collect(),
        observations: facts.into_iter().map(|fact| Observation { fact, observed_at: NOW }).collect(),
        now: NOW,
        stale_after_ms: 1000,
    }
}

/// Links as `a-b confidence`, with the shorter id `3` for `device:3`.
fn links(map: &TopologyMap) -> Vec<String> {
    let short = |id: &str| id.trim_start_matches("device:").to_owned();
    let mut links: Vec<_> = map
        .edges
        .iter()
        .map(|edge| {
            let (a, b) = (short(&edge.source), short(&edge.target));
            format!("{}~{} {:?}", a.clone().min(b.clone()), a.max(b), edge.confidence)
        })
        .collect();
    links.sort();
    links
}

fn check_evidence(map: &TopologyMap) {
    for edge in &map.edges {
        assert!(!edge.evidence.is_empty(), "{} has no evidence", edge.id);
        for end in [&edge.source, &edge.target] {
            assert!(map.nodes.iter().any(|node| node.id == *end), "{} ends nowhere", edge.id);
        }
    }
}

fn ports(device_id: i64, port: &str, ids: &[i64]) -> Fact {
    Fact::PortMacs { device_id, port: port.into(), macs: ids.iter().map(|id| mac(*id)).collect() }
}

fn lldp(observer: Observer, port: &str, remote: RemoteDevice) -> Fact {
    Fact::Neighbor { observer, method: EvidenceMethod::SnmpLldp, local_port: Some(port.into()), remote }
}

fn hop(last: u8) -> Option<Ipv4Addr> {
    Some(Ipv4Addr::new(10, 0, 0, last))
}

#[test]
fn a_single_router_gives_a_logical_map_without_physical_claims() {
    let map = map(1..=4, vec![]);
    check_evidence(&map);
    assert_eq!(links(&map), ["1~2 Strong", "1~3 Strong", "1~4 Strong", "1~internet Weak"]);
    assert!(map.edges.iter().all(|edge| !edge.is_physical && edge.confidence < Confidence::Confirmed));
    assert!(map.notes[0].contains("not known"));
}

#[test]
fn double_nat_shows_both_routers_in_order() {
    let trace = Fact::Trace {
        hops: vec![Some(Ipv4Addr::new(192, 168, 1, 1)), hop(1), Some([203, 0, 113, 1].into())],
    };
    let map = map(1..=2, vec![trace]);
    check_evidence(&map);
    assert!(links(&map).contains(&"1~hop:10.0.0.1 Strong".to_owned()));
    assert!(links(&map).contains(&"hop:10.0.0.1~internet Strong".to_owned()));
    assert!(map.notes.iter().any(|note| note.contains("double NAT")));
    // The gateway must not also be linked to the Internet directly.
    assert!(!links(&map).iter().any(|link| link.starts_with("1~internet")));
}

#[test]
fn silent_routers_make_the_path_less_certain() {
    let trace = Fact::Trace { hops: vec![None, None, Some([203, 0, 113, 1].into())] };
    let map = map(1..=2, vec![trace]);
    let edge = map.edges.iter().find(|edge| edge.source == "internet").unwrap();
    assert_eq!(edge.confidence, Confidence::Weak);
    assert!(edge.evidence[0].text.contains("1 router(s) that stayed silent"));
    assert!(map.notes.iter().all(|note| !note.contains("double NAT")));
}

/// Gateway, main router, and two routers of the provider with private addresses.
fn through_two_providers() -> Fact {
    let provider = [Some([10, 99, 0, 1].into()), None, Some([172, 31, 5, 9].into())];
    let mut hops = vec![Some(Ipv4Addr::new(192, 168, 1, 1)), hop(1)];
    hops.extend(provider);
    hops.push(Some([203, 0, 113, 1].into()));
    Fact::Trace { hops }
}

#[test]
fn routers_of_the_provider_are_not_drawn_as_own_routers() {
    let main = Ipv4Addr::new(10, 0, 0, 1);
    for (is_proven, facts) in [
        (true, vec![through_two_providers(), Fact::DialsProvider { router: main }]),
        (false, vec![through_two_providers()]),
    ] {
        let map = map(1..=2, facts);
        check_evidence(&map);
        let expected = ["1~2 Strong", "1~hop:10.0.0.1 Strong", "hop:10.0.0.1~internet Strong"];
        assert_eq!(links(&map), expected);
        let router = map.nodes.iter().find(|node| node.id == "hop:10.0.0.1").unwrap();
        assert_eq!(router.label, if is_proven { "Main router" } else { "Router 1" });
        let evidence = &map.edges.iter().find(|edge| edge.id.contains("internet")).unwrap().evidence;
        assert!(evidence.iter().any(|item| item.text.contains("10.99.0.1, 172.31.5.9")));
        assert_eq!(map.notes.iter().any(|note| note.contains("not shown")), !is_proven);
    }
}

#[test]
fn a_gateway_that_dials_in_itself_is_the_only_router() {
    let gateway = Ipv4Addr::new(192, 168, 1, 1);
    let map = map(1..=2, vec![through_two_providers(), Fact::DialsProvider { router: gateway }]);
    assert_eq!(links(&map), ["1~2 Strong", "1~internet Strong"]);
    assert!(map.notes.iter().all(|note| !note.contains("double NAT")));
}

#[test]
fn devices_in_the_network_of_the_main_router_are_placed_by_evidence() {
    let main = Ipv4Addr::new(10, 0, 0, 1);
    let trace = Fact::Trace { hops: vec![None, Some(main), Some([203, 0, 113, 1].into())] };
    let behind =
        |device_id| Fact::Behind { device_id, router: Ipv4Addr::new(192, 168, 1, 1), is_router: false };
    // The devices 3 to 5 are in the other network: the main router, one with evidence, one without.
    let mut input = input(1..=5, vec![trace, behind(3), behind(4), behind(99)]);
    for (device, last) in input.devices[2..].iter_mut().zip(1..) {
        device.macs.clear();
        device.ips = vec![Ipv4Addr::new(10, 0, 0, last)];
    }
    let map = build(input);
    check_evidence(&map);
    let expected = ["1~2 Strong", "1~3 Strong", "1~4 Strong", "3~internet Strong"];
    assert_eq!(links(&map), expected);
    assert!(map.nodes.iter().any(|node| node.id == "device:5"));
}

#[test]
fn carrier_grade_nat_is_not_called_double_nat() {
    let hops = vec![None, Some([100, 64, 0, 1].into()), Some([203, 0, 113, 1].into())];
    let map = map(1..=2, vec![Fact::Trace { hops }]);
    assert!(links(&map).contains(&"1~internet Strong".to_owned()));
    assert!(map.notes.iter().all(|note| !note.contains("double NAT")));
}

#[test]
fn a_switch_with_snmp_places_each_device_on_its_port() {
    // Device 9 is the switch. The router is found by LLDP, the rest by the forwarding table.
    let router = RemoteDevice { mac: Some(mac(1)), port: Some("lan1".into()), ..Default::default() };
    let facts = vec![
        lldp(Observer::Device(9), "1", router),
        ports(9, "1", &[1]),
        ports(9, "2", &[2]),
        ports(9, "3", &[3]),
    ];
    let mut input = input(1..=3, facts);
    input.devices.push(device(9, DeviceCategory::Switch));
    let map = build(input);
    check_evidence(&map);
    assert_eq!(links(&map), ["1~9 Confirmed", "1~internet Weak", "2~9 Strong", "3~9 Strong"]);
    let uplink = map.edges.iter().find(|edge| edge.confidence == Confidence::Confirmed).unwrap();
    assert_eq!((uplink.source_port.as_deref(), uplink.target_port.as_deref()), (Some("1"), Some("lan1")));
    assert!(map.nodes.iter().all(|node| node.kind != NodeKind::Segment), "every path is known");
}

#[test]
fn an_unmanaged_switch_appears_as_an_unknown_device() {
    let facts = vec![ports(1, "lan1", &[2]), ports(1, "lan2", &[3, 4, 5])];
    let map = map(1..=5, facts);
    check_evidence(&map);
    let hidden = map.nodes.iter().find(|node| node.kind == NodeKind::UnknownDevice).unwrap();
    assert_eq!(hidden.id, "port:1:lan2");
    assert!(links(&map).contains(&"1~port:1:lan2 Weak".to_owned()));
    assert!(links(&map).contains(&"1~2 Strong".to_owned()));
    assert_eq!(links(&map).iter().filter(|link| link.contains("~port:1:lan2 Weak")).count(), 4);
}

#[test]
fn two_switches_without_lldp_are_linked_when_they_see_each_other() {
    // 1 (port a) -- (port x) 5; device 3 hangs on switch 1, device 4 on switch 5.
    let facts =
        vec![ports(1, "a", &[5, 4]), ports(1, "b", &[3]), ports(5, "x", &[1, 3]), ports(5, "y", &[4])];
    let map = map(1..=5, facts);
    check_evidence(&map);
    for link in ["1~5 Strong", "1~3 Strong", "4~5 Strong"] {
        assert!(links(&map).contains(&link.to_owned()), "{link}: {:?}", links(&map));
    }
    assert!(map.nodes.iter().all(|node| node.kind != NodeKind::UnknownDevice));
}

#[test]
fn a_device_alone_on_two_ports_is_a_contradiction() {
    let map = map(1..=5, vec![ports(1, "a", &[3]), ports(5, "x", &[3])]);
    let claims: Vec<_> = map.edges.iter().filter(|edge| edge.is_physical).collect();
    assert_eq!(claims.len(), 2);
    assert!(claims.iter().all(|edge| edge.has_conflict && edge.confidence == Confidence::Weak));
}

#[test]
fn neighbors_outside_the_scan_are_shown_as_unknown_devices() {
    let core =
        RemoteDevice { name: Some("core-1".into()), category: DeviceCategory::Switch, ..Default::default() };
    let map = map(1..=2, vec![lldp(Observer::ThisComputer, "eth0", core)]);
    let node = map.nodes.iter().find(|node| node.label == "core-1").unwrap();
    assert_eq!((node.kind, node.category), (NodeKind::UnknownDevice, DeviceCategory::Switch));
    assert!(links(&map).contains(&"2~neighbor:core-1 Confirmed".to_owned()));
}

#[test]
fn both_ends_reporting_a_link_still_make_one_link() {
    let to = |id| RemoteDevice { mac: Some(mac(id)), ..Default::default() };
    let facts = vec![lldp(Observer::Device(1), "p1", to(3)), lldp(Observer::Device(3), "p3", to(1))];
    let map = map(1..=3, facts);
    let edge = map.edges.iter().find(|edge| edge.confidence == Confidence::Confirmed).unwrap();
    assert_eq!(map.edges.iter().filter(|edge| edge.is_physical).count(), 1);
    assert_eq!((edge.source_port.as_deref(), edge.target_port.as_deref()), (Some("p1"), Some("p3")));
    assert_eq!(edge.evidence.len(), 2);
}

#[test]
fn wifi_is_never_confirmed_and_depends_on_the_access_point_address() {
    let wifi = |bssid: &str| vec![Fact::Wifi { bssid: bssid.into(), ssid: Some("Example".into()) }];
    let same = map(1..=3, wifi(&mac(1)));
    assert_eq!(links(&same), ["1~2 Strong", "1~3 Strong", "1~internet Weak"]);
    let similar = map(1..=3, wifi("02:00:5e:00:01:03"));
    assert!(links(&similar).contains(&"1~2 Weak".to_owned()));
    let other = map(1..=3, wifi("00:00:5e:00:99:99"));
    assert!(links(&other).contains(&"2~bssid:00:00:5e:00:99:99 Strong".to_owned()));
    assert!(links(&other).contains(&"1~bssid:00:00:5e:00:99:99 Weak".to_owned()));
    for map in [same, similar, other] {
        check_evidence(&map);
        assert!(map.edges.iter().all(|edge| edge.confidence < Confidence::Confirmed));
    }
}

#[test]
fn links_lose_confidence_with_time_but_manual_ones_do_not() {
    let facts = vec![
        lldp(Observer::Device(1), "p1", RemoteDevice { mac: Some(mac(3)), ..Default::default() }),
        Fact::Link { a: 3, b: 4, connection: ConnectionType::Ethernet },
    ];
    let mut input = input(1..=4, facts);
    input.now = NOW + 2000;
    let map = build(input);
    let find = |id: &str| map.edges.iter().find(|edge| edge.id == id).unwrap();
    assert_eq!(find("device:1|device:3").confidence, Confidence::Strong);
    assert!(find("device:1|device:3").is_stale);
    assert!(find("device:3|device:4").is_manual && !find("device:3|device:4").is_stale);
}

#[test]
fn devices_without_proof_stay_unconnected() {
    let mut input = input(1..=3, vec![]);
    input.devices[2].macs.clear(); // found by ping only, for example behind a router
    let map = build(input);
    assert!(map.nodes.iter().any(|node| node.id == "device:3"));
    assert!(!links(&map).iter().any(|link| link.starts_with("3~")));
}

#[test]
fn facts_survive_storage() {
    let fact = lldp(Observer::Device(4), "p", RemoteDevice { mac: Some(mac(1)), ..Default::default() });
    let text = serde_json::to_string(&fact).unwrap();
    assert_eq!(serde_json::from_str::<Fact>(&text).unwrap(), fact);
}

/// The labels of an otherwise unnamed network, in the order of the ids.
fn names(categories: &[DeviceCategory], facts: Vec<Fact>) -> Vec<String> {
    let mut input = input(1..=1, facts);
    input.devices = (1..).zip(categories).map(|(id, category)| device(id, *category)).collect();
    for device in &mut input.devices {
        device.hostname = None;
        device.is_this_computer = false;
    }
    build(input).nodes.into_iter().filter(|node| node.device.is_some()).map(|node| node.label).collect()
}

#[test]
fn devices_without_a_name_are_named_by_role() {
    use DeviceCategory::{Gateway, Printer, Router, Smartphone, Switch, Unknown};
    // The same rules give other names in other networks.
    assert_eq!(names(&[Gateway, Unknown, Printer], vec![]), ["Router", "192.168.1.2", "Printer"]);
    assert_eq!(
        names(&[Gateway, Switch, Switch, Smartphone, Router], vec![]),
        ["Router 1", "Switch 1", "Switch 2", "Smartphone", "Router 2"]
    );
    let dials = |router| vec![through_two_providers(), Fact::DialsProvider { router }];
    let (gateway, main) = (Ipv4Addr::new(192, 168, 1, 1), Ipv4Addr::new(10, 0, 0, 1));
    assert_eq!(names(&[Gateway, Router], dials(gateway)), ["Main router", "Router 2"]);
    assert_eq!(names(&[Gateway, Router], dials(main)), ["Router 2", "Router 3"]);
    // Without proof of the main router, the place still counts.
    assert_eq!(names(&[Gateway], vec![through_two_providers()]), ["Router 2"]);
}

#[test]
fn names_are_kept_and_another_address_is_not_another_router() {
    let facts = vec![through_two_providers(), Fact::DialsProvider { router: Ipv4Addr::new(10, 0, 0, 1) }];
    assert!(map(1..=2, facts).nodes.iter().any(|node| node.label == "host1"));
    let gateway = Ipv4Addr::new(192, 168, 1, 1);
    let alias = vec![Fact::Behind { device_id: 2, router: gateway, is_router: true }];
    let categories = [DeviceCategory::Gateway, DeviceCategory::Router];
    assert_eq!(names(&categories, alias), ["Router", "192.168.1.2"]);
}

#[test]
fn without_a_router_the_devices_share_a_node_for_the_network() {
    let mut alone = input(1..=2, vec![]);
    alone.gateway = None;
    let map = build(alone);
    check_evidence(&map);
    assert_eq!(links(&map), ["1~segment Strong", "2~segment Strong"]);
}
