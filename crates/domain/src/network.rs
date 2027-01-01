//! Network interfaces and routes of this computer.

use std::net::IpAddr;

use ipnet::IpNet;
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum InterfaceKind {
    Ethernet,
    Wifi,
    Virtual,
    Vpn,
    Loopback,
    Unknown,
}

impl InterfaceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ethernet => "ethernet",
            Self::Wifi => "wifi",
            Self::Virtual => "virtual",
            Self::Vpn => "vpn",
            Self::Loopback => "loopback",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum LinkStatus {
    Up,
    /// Enabled, but with no cable, association or peer.
    NoLink,
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum DhcpStatus {
    Enabled,
    Disabled,
    Unknown,
}

impl DhcpStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Enabled => "enabled",
            Self::Disabled => "disabled",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct InterfaceAddress {
    pub address: IpAddr,
    pub prefix_length: u8,
    pub netmask: IpAddr,
    /// Network in CIDR notation, for example `192.0.2.0/24`.
    pub network: String,
}

impl From<IpNet> for InterfaceAddress {
    fn from(net: IpNet) -> Self {
        Self {
            address: net.addr(),
            prefix_length: net.prefix_len(),
            netmask: net.netmask(),
            network: net.trunc().to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct WifiInfo {
    pub ssid: Option<String>,
    pub bssid: Option<String>,
    pub signal_percent: Option<u8>,
    pub frequency_mhz: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct NetworkInterface {
    /// Stable key given by the OS: the name on Linux, the adapter GUID on Windows.
    pub id: String,
    pub index: u32,
    pub name: String,
    pub description: Option<String>,
    pub kind: InterfaceKind,
    pub status: LinkStatus,
    pub mac: Option<String>,
    pub ipv4: Vec<InterfaceAddress>,
    pub ipv6: Vec<InterfaceAddress>,
    pub gateways: Vec<IpAddr>,
    pub dns_servers: Vec<IpAddr>,
    pub dhcp: DhcpStatus,
    pub mtu: Option<u32>,
    pub wifi: Option<WifiInfo>,
}

impl NetworkInterface {
    fn can_be_chosen_automatically(&self) -> bool {
        matches!(self.kind, InterfaceKind::Ethernet | InterfaceKind::Wifi)
            && self.status == LinkStatus::Up
            && !self.ipv4.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Route {
    /// Destination in CIDR notation; `0.0.0.0/0` or `::/0` is a default route.
    pub destination: String,
    pub gateway: Option<IpAddr>,
    pub interface_index: u32,
    pub interface_name: Option<String>,
    pub metric: u32,
    /// Linux routing table number. `None` where the OS has a single table.
    pub table: Option<u32>,
}

/// Linux `main` table. Others only apply through policy rules, for example from a VPN.
const MAIN_TABLE: u32 = 254;

impl Route {
    pub fn is_default(&self) -> bool {
        matches!(self.destination.as_str(), "0.0.0.0/0" | "::/0")
    }

    fn is_in_main_table(&self) -> bool {
        self.table.is_none_or(|table| table == MAIN_TABLE)
    }
}

/// Part of the information could not be read; the rest is still valid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProbeWarning {
    pub message: String,
    pub remediation: Option<String>,
}

/// What the OS reported, before any selection is made.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetworkState {
    pub interfaces: Vec<NetworkInterface>,
    pub routes: Vec<Route>,
    pub warnings: Vec<ProbeWarning>,
}

impl NetworkState {
    /// Gateways come from the routing table, lowest metric first, so both views always agree.
    #[must_use]
    pub fn with_gateways_from_routes(mut self) -> Self {
        self.routes.sort_by(|a, b| {
            (!a.is_default(), a.table != Some(MAIN_TABLE), a.metric, &a.destination).cmp(&(
                !b.is_default(),
                b.table != Some(MAIN_TABLE),
                b.metric,
                &b.destination,
            ))
        });
        for interface in &mut self.interfaces {
            interface.gateways.clear();
            for route in self.routes.iter().filter(|route| {
                route.is_default() && route.is_in_main_table() && route.interface_index == interface.index
            }) {
                if let Some(gateway) = route.gateway
                    && !interface.gateways.contains(&gateway)
                {
                    interface.gateways.push(gateway);
                }
            }
        }
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SelectionSource {
    User,
    Automatic,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct InterfaceSelection {
    pub interface_id: String,
    pub source: SelectionSource,
}

/// Picks the interface to work with. The user's choice wins while that interface exists.
/// Automatic choice never lands on a virtual or VPN interface.
pub fn select_interface(state: &NetworkState, preferred: Option<&str>) -> Option<InterfaceSelection> {
    let pick = |interface: &NetworkInterface, source| InterfaceSelection {
        interface_id: interface.id.clone(),
        source,
    };
    if let Some(chosen) = preferred.and_then(|id| state.interfaces.iter().find(|i| i.id == id)) {
        return Some(pick(chosen, SelectionSource::User));
    }
    let default_metric = |interface: &NetworkInterface| {
        state
            .routes
            .iter()
            .filter(|route| {
                route.is_default() && route.is_in_main_table() && route.interface_index == interface.index
            })
            .map(|route| route.metric)
            .min()
    };
    state
        .interfaces
        .iter()
        .filter(|interface| interface.can_be_chosen_automatically())
        .min_by_key(|interface| default_metric(interface).map_or((1, 0), |metric| (0, metric)))
        .map(|interface| pick(interface, SelectionSource::Automatic))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct NetworkSnapshot {
    pub interfaces: Vec<NetworkInterface>,
    pub routes: Vec<Route>,
    pub selection: Option<InterfaceSelection>,
    pub warnings: Vec<ProbeWarning>,
}

impl NetworkSnapshot {
    pub fn new(state: NetworkState, preferred: Option<&str>) -> Self {
        let selection = select_interface(&state, preferred);
        Self { interfaces: state.interfaces, routes: state.routes, selection, warnings: state.warnings }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn interface(index: u32, name: &str, kind: InterfaceKind) -> NetworkInterface {
        let net: IpNet = format!("192.0.2.{index}/24").parse().unwrap();
        NetworkInterface {
            id: name.into(),
            index,
            name: name.into(),
            description: None,
            kind,
            status: LinkStatus::Up,
            mac: None,
            ipv4: vec![net.into()],
            ipv6: vec![],
            gateways: vec![],
            dns_servers: vec![],
            dhcp: DhcpStatus::Unknown,
            mtu: None,
            wifi: None,
        }
    }

    fn default_route(index: u32, metric: u32, table: Option<u32>) -> Route {
        Route {
            destination: "0.0.0.0/0".into(),
            gateway: Some(format!("192.0.2.{}", 200 + index).parse().unwrap()),
            interface_index: index,
            interface_name: None,
            metric,
            table,
        }
    }

    fn state(interfaces: Vec<NetworkInterface>, routes: Vec<Route>) -> NetworkState {
        NetworkState { interfaces, routes, warnings: vec![] }
    }

    fn selected(state: &NetworkState, preferred: Option<&str>) -> Option<(String, SelectionSource)> {
        select_interface(state, preferred).map(|s| (s.interface_id, s.source))
    }

    #[test]
    fn derives_netmask_and_network() {
        let address = InterfaceAddress::from("192.0.2.77/26".parse::<IpNet>().unwrap());
        assert_eq!(address.netmask.to_string(), "255.255.255.192");
        assert_eq!(address.network, "192.0.2.64/26");
    }

    #[test]
    fn automatic_choice_follows_the_lowest_default_metric() {
        let state = state(
            vec![interface(1, "eth0", InterfaceKind::Ethernet), interface(2, "wlan0", InterfaceKind::Wifi)],
            vec![default_route(1, 600, Some(254)), default_route(2, 100, Some(254))],
        );
        assert_eq!(selected(&state, None), Some(("wlan0".into(), SelectionSource::Automatic)));
    }

    #[test]
    fn automatic_choice_skips_vpn_and_virtual_even_when_they_hold_the_default_route() {
        let mut candidates =
            vec![interface(1, "tun0", InterfaceKind::Vpn), interface(2, "docker0", InterfaceKind::Virtual)];
        let routes = vec![default_route(1, 1, None)];
        assert_eq!(selected(&state(candidates.clone(), routes.clone()), None), None);
        candidates.push(interface(3, "eth0", InterfaceKind::Ethernet));
        assert_eq!(
            selected(&state(candidates, routes), None),
            Some(("eth0".into(), SelectionSource::Automatic))
        );
    }

    #[test]
    fn user_may_choose_a_vpn_and_falls_back_when_it_disappears() {
        let eth = interface(1, "eth0", InterfaceKind::Ethernet);
        let vpn = interface(2, "tun0", InterfaceKind::Vpn);
        let with_vpn = state(vec![eth.clone(), vpn], vec![]);
        assert_eq!(selected(&with_vpn, Some("tun0")), Some(("tun0".into(), SelectionSource::User)));
        let without_vpn = state(vec![eth], vec![]);
        assert_eq!(selected(&without_vpn, Some("tun0")), Some(("eth0".into(), SelectionSource::Automatic)));
    }

    #[test]
    fn disconnected_interfaces_are_not_chosen() {
        let mut eth = interface(1, "eth0", InterfaceKind::Ethernet);
        eth.status = LinkStatus::NoLink;
        assert_eq!(selected(&state(vec![eth], vec![]), None), None);
    }

    #[test]
    fn gateways_come_from_the_main_table_ordered_by_metric() {
        let mut backup = default_route(1, 900, Some(254));
        backup.gateway = Some("192.0.2.250".parse().unwrap());
        let policy = Route { gateway: Some("192.0.2.9".parse().unwrap()), ..default_route(1, 1, Some(52)) };
        let state = state(
            vec![interface(1, "eth0", InterfaceKind::Ethernet)],
            vec![backup, policy, default_route(1, 100, Some(254))],
        )
        .with_gateways_from_routes();
        let gateways: Vec<String> = state.interfaces[0].gateways.iter().map(ToString::to_string).collect();
        assert_eq!(gateways, ["192.0.2.201", "192.0.2.250"]);
        assert_eq!(state.routes[0].metric, 100);
    }
}
