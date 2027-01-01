//! The part of interface discovery that `netdev` covers the same way on every OS.

use ipnet::IpNet;
use netscope_domain::network::{DhcpStatus, InterfaceKind, LinkStatus, NetworkInterface};

pub fn from_netdev(source: &netdev::Interface, kind: InterfaceKind) -> NetworkInterface {
    let status = match (source.is_up(), source.is_running()) {
        (false, _) => LinkStatus::Disabled,
        (true, false) => LinkStatus::NoLink,
        (true, true) => LinkStatus::Up,
    };
    NetworkInterface {
        id: source.name.clone(),
        index: source.index,
        name: source.friendly_name.clone().unwrap_or_else(|| source.name.clone()),
        description: source.description.clone(),
        kind,
        status,
        mac: source.mac_addr.map(|mac| mac.to_string()).filter(|mac| mac != "00:00:00:00:00:00"),
        ipv4: source.ipv4.iter().map(|net| IpNet::V4(*net).into()).collect(),
        ipv6: source.ipv6.iter().map(|net| IpNet::V6(*net).into()).collect(),
        gateways: vec![], // filled from the routing table
        dns_servers: source.dns_servers.clone(),
        dhcp: match source.dhcp_v4_enabled {
            Some(true) => DhcpStatus::Enabled,
            Some(false) => DhcpStatus::Disabled,
            None => DhcpStatus::Unknown,
        },
        mtu: source.mtu,
        wifi: None,
    }
}
