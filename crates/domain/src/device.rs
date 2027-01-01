//! Devices found on a network, and what was observed about them.

use std::{
    collections::{BTreeSet, HashMap},
    net::Ipv4Addr,
};

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::fingerprint::Evidence;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum DeviceCategory {
    Gateway,
    Router,
    Switch,
    AccessPoint,
    Server,
    Desktop,
    Laptop,
    Smartphone,
    Printer,
    Iot,
    Camera,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum DeviceStatus {
    Online,
    Offline,
    Unknown,
}

/// What made a host visible during a scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SeenBy {
    ThisComputer,
    Arp,
    Icmp,
    Mdns,
    Ssdp,
    Tcp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum HostnameSource {
    ThisComputer,
    Dns,
    Mdns,
    Netbios,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ServiceSource {
    Mdns,
    Ssdp,
}

/// A service the device announced by itself.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DeviceService {
    pub source: ServiceSource,
    /// For example `_ipp._tcp` or `urn:schemas-upnp-org:device:InternetGatewayDevice:1`.
    pub kind: String,
    /// Instance name (mDNS) or server text (SSDP).
    pub name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PortServiceSource {
    /// The service introduced itself.
    Banner,
    /// Only the usual meaning of the port number.
    PortNumber,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct OpenPort {
    pub port: u16,
    pub service: Option<String>,
    pub service_source: Option<PortServiceSource>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HostObservation {
    pub ip: Ipv4Addr,
    pub mac: Option<String>,
    pub rtt_us: Option<u32>,
    pub seen_by: BTreeSet<SeenBy>,
    pub hostname: Option<String>,
    pub hostname_source: Option<HostnameSource>,
    pub vendor: Option<String>,
    pub services: BTreeSet<DeviceService>,
    /// `None` when ports were not scanned.
    pub open_ports: Option<Vec<OpenPort>>,
    pub category: DeviceCategory,
    pub category_score: u8,
    pub category_evidence: Vec<Evidence>,
    pub os_name: Option<String>,
    pub os_evidence: Option<String>,
}

impl HostObservation {
    pub fn new(ip: Ipv4Addr) -> Self {
        Self {
            ip,
            mac: None,
            rtt_us: None,
            seen_by: BTreeSet::new(),
            hostname: None,
            hostname_source: None,
            vendor: None,
            services: BTreeSet::new(),
            open_ports: None,
            category: DeviceCategory::Unknown,
            category_score: 0,
            category_evidence: vec![],
            os_name: None,
            os_evidence: None,
        }
    }

    pub fn is_this_computer(&self) -> bool {
        self.seen_by.contains(&SeenBy::ThisComputer)
    }

    /// Earlier sources are more reliable, so the first name found is kept.
    pub fn name_if_missing(&mut self, name: Option<String>, source: HostnameSource) {
        if self.hostname.is_none() && name.is_some() {
            self.hostname = name;
            self.hostname_source = Some(source);
        }
    }
}

/// Phones and laptops use made-up addresses that say nothing about the vendor.
pub fn is_randomized_mac(mac: &str) -> bool {
    mac.get(..2).and_then(|byte| u8::from_str_radix(byte, 16).ok()).is_some_and(|byte| byte & 0b10 != 0)
}

/// One MAC answering for more addresses than this is a router replying for others (proxy ARP).
const MOST_ADDRESSES_PER_DEVICE: usize = 8;

/// Groups observations into devices: by MAC where it identifies a device, otherwise by address.
pub fn group_by_identity(observations: Vec<HostObservation>) -> Vec<(String, Vec<HostObservation>)> {
    let mut addresses_per_mac: HashMap<String, usize> = HashMap::new();
    for mac in observations.iter().filter_map(|observation| observation.mac.clone()) {
        *addresses_per_mac.entry(mac).or_default() += 1;
    }
    let mut groups: Vec<(String, Vec<HostObservation>)> = vec![];
    for observation in observations {
        let key = match &observation.mac {
            Some(mac) if addresses_per_mac[mac] <= MOST_ADDRESSES_PER_DEVICE => format!("mac:{mac}"),
            _ => format!("ip:{}", observation.ip),
        };
        match groups.iter_mut().find(|(existing, _)| *existing == key) {
            Some((_, group)) => group.push(observation),
            None => groups.push((key, vec![observation])),
        }
    }
    groups
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: i64,
    pub network_id: i64,
    pub custom_name: Option<String>,
    pub hostname: Option<String>,
    pub hostname_source: Option<HostnameSource>,
    pub vendor: Option<String>,
    /// What to show: the user's correction if there is one, otherwise the detected category.
    pub category: DeviceCategory,
    pub category_is_manual: bool,
    pub detected_category: DeviceCategory,
    pub category_score: u8,
    pub category_evidence: Vec<Evidence>,
    pub os_name: Option<String>,
    pub os_evidence: Option<String>,
    pub status: DeviceStatus,
    pub is_this_computer: bool,
    pub last_rtt_us: Option<u32>,
    pub first_seen_at: i64,
    pub last_seen_at: i64,
    pub ips: Vec<Ipv4Addr>,
    pub macs: Vec<String>,
    pub has_randomized_mac: bool,
    pub open_ports: Vec<OpenPort>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DeviceSighting {
    pub scan_id: i64,
    pub ip: Ipv4Addr,
    pub rtt_us: Option<u32>,
    pub seen_by: BTreeSet<SeenBy>,
    pub observed_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum DeviceEventKind {
    Discovered,
    Online,
    Offline,
    IpChanged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DeviceEvent {
    pub kind: DeviceEventKind,
    pub detail: Option<String>,
    pub occurred_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DeviceDetail {
    pub network_id: i64,
    pub device: Device,
    pub services: Vec<DeviceService>,
    /// Newest first.
    pub sightings: Vec<DeviceSighting>,
    pub events: Vec<DeviceEvent>,
}

/// A network this computer has scanned or monitored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct KnownNetwork {
    pub id: i64,
    pub label: Option<String>,
    pub cidr: String,
    pub gateway_ip: Option<String>,
    pub gateway_mac: Option<String>,
    /// `None` when it was only monitored so far.
    pub last_scan_at: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(last: u8, mac: Option<&str>) -> HostObservation {
        HostObservation { mac: mac.map(Into::into), ..HostObservation::new(Ipv4Addr::new(192, 168, 1, last)) }
    }

    #[test]
    fn one_device_with_two_addresses_stays_one_device() {
        let groups = group_by_identity(vec![seen(1, Some("a")), seen(2, None), seen(3, Some("a"))]);
        let summary: Vec<_> = groups.iter().map(|(key, group)| (key.as_str(), group.len())).collect();
        assert_eq!(summary, [("mac:a", 2), ("ip:192.168.1.2", 1)]);
    }

    #[test]
    fn a_router_answering_for_others_does_not_swallow_them() {
        let groups = group_by_identity((1..=9).map(|last| seen(last, Some("router"))).collect());
        assert_eq!(groups.len(), 9);
        assert_eq!(groups[0].0, "ip:192.168.1.1");
    }

    #[test]
    fn recognises_randomized_addresses() {
        assert!(is_randomized_mac("da:a1:19:00:00:01"));
        assert!(!is_randomized_mac("b8:27:eb:00:00:01"));
        assert!(!is_randomized_mac(""));
    }
}
