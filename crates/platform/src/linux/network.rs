use std::{fs, path::Path};

use netscope_application::{AppError, AppResult, ErrorCode};
use netscope_domain::network::{DhcpStatus, InterfaceKind, LinkStatus, NetworkState, ProbeWarning};

use super::{
    dbus::{self, SystemBus},
    routes,
};
use crate::interface::from_netdev;

#[derive(Default)]
pub struct NetworkSource {
    bus: SystemBus,
}

impl NetworkSource {
    pub async fn read(&self) -> AppResult<NetworkState> {
        let found = tokio::task::spawn_blocking(netdev::get_interfaces).await.map_err(|error| {
            AppError::new(
                ErrorCode::NetworkProbeFailed,
                format!("Network interfaces could not be read: {error}"),
            )
        })?;
        let mut warnings = vec![];
        let (mut routes, dhcp_interfaces) = routes::read().await.unwrap_or_else(|error| {
            warnings.push(ProbeWarning {
                message: format!("The routing table could not be read: {error}"),
                remediation: None,
            });
            Default::default()
        });
        let resolved_dns = self.bus.dns_servers().await;

        let mut interfaces = Vec::with_capacity(found.len());
        for source in &found {
            let mut interface = from_netdev(source, kind(Path::new("/sys/class/net"), &source.name));
            if let Some(dns) = &resolved_dns {
                interface.dns_servers = dns.for_interface(source.index, source.default);
            } else {
                interface.dns_servers.retain(|server| !dbus::is_local_stub(server));
            }
            let is_physical = matches!(interface.kind, InterfaceKind::Ethernet | InterfaceKind::Wifi);
            if is_physical && interface.status == LinkStatus::Up {
                let details = self.bus.network_manager_details(&source.name).await.unwrap_or_default();
                interface.wifi = details.wifi.filter(|_| interface.kind == InterfaceKind::Wifi);
                interface.dhcp = match details.uses_dhcp {
                    Some(true) => DhcpStatus::Enabled,
                    Some(false) if !interface.ipv4.is_empty() => DhcpStatus::Disabled,
                    // Without NetworkManager, a route installed by a DHCP client is proof enough.
                    _ if dhcp_interfaces.contains(&source.index) => DhcpStatus::Enabled,
                    _ => DhcpStatus::Unknown,
                };
            }
            interfaces.push(interface);
        }
        interfaces.sort_by_key(|interface| interface.index);
        for route in &mut routes {
            route.interface_name =
                interfaces.iter().find(|i| i.index == route.interface_index).map(|i| i.name.clone());
        }
        Ok(NetworkState { interfaces, routes, warnings })
    }
}

const ARPHRD_ETHER: u32 = 1;
const ARPHRD_PPP: u32 = 512;
const ARPHRD_LOOPBACK: u32 = 772;
const ARPHRD_NONE: u32 = 65534;
const IFF_TAP: u32 = 0x2;

/// Classifies an interface from what the kernel says about it, not from its name.
fn kind(sysfs: &Path, name: &str) -> InterfaceKind {
    let directory = sysfs.join(name);
    let read = |file: &str| fs::read_to_string(directory.join(file)).ok();
    let Some(link_type) = read("type").and_then(|value| value.trim().parse::<u32>().ok()) else {
        return InterfaceKind::Unknown;
    };
    let device_type = read("uevent").unwrap_or_default();
    let is_device_type = |expected: &str| {
        device_type.lines().any(|line| line.strip_prefix("DEVTYPE=").is_some_and(|value| value == expected))
    };

    if link_type == ARPHRD_LOOPBACK {
        return InterfaceKind::Loopback;
    }
    if directory.join("wireless").exists() || directory.join("phy80211").exists() || is_device_type("wlan") {
        return InterfaceKind::Wifi;
    }
    // TUN devices carry IP packets for VPNs; TAP devices are mostly virtual machine ports.
    if let Some(flags) = read("tun_flags") {
        let flags = u32::from_str_radix(flags.trim().trim_start_matches("0x"), 16).unwrap_or_default();
        return if flags & IFF_TAP == 0 { InterfaceKind::Vpn } else { InterfaceKind::Virtual };
    }
    if is_device_type("wireguard") || matches!(link_type, ARPHRD_NONE | ARPHRD_PPP) {
        return InterfaceKind::Vpn;
    }
    match (directory.join("device").exists(), link_type) {
        (false, _) => InterfaceKind::Virtual,
        (true, ARPHRD_ETHER) => InterfaceKind::Ethernet,
        (true, _) => InterfaceKind::Unknown,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Builds a fake sysfs entry; names ending in `/` become folders.
    fn classify(entries: &[(&str, &str)]) -> InterfaceKind {
        let sysfs = tempfile::tempdir().unwrap();
        let directory = sysfs.path().join("if0");
        fs::create_dir(&directory).unwrap();
        for (name, content) in entries {
            match name.strip_suffix('/') {
                Some(folder) => fs::create_dir(directory.join(folder)).unwrap(),
                None => fs::write(directory.join(name), content).unwrap(),
            }
        }
        kind(sysfs.path(), "if0")
    }

    #[test]
    fn classifies_interfaces_from_kernel_facts() {
        let cases: [(&[(&str, &str)], InterfaceKind); 9] = [
            (&[("type", "772\n")], InterfaceKind::Loopback),
            (&[("type", "1\n"), ("device/", "")], InterfaceKind::Ethernet),
            (&[("type", "1\n"), ("device/", ""), ("wireless/", "")], InterfaceKind::Wifi),
            (&[("type", "1\n"), ("uevent", "DEVTYPE=bridge\n")], InterfaceKind::Virtual),
            (&[("type", "65534\n"), ("tun_flags", "0x1001\n")], InterfaceKind::Vpn),
            (&[("type", "1\n"), ("tun_flags", "0x1002\n")], InterfaceKind::Virtual),
            (&[("type", "65534\n"), ("uevent", "DEVTYPE=wireguard\n")], InterfaceKind::Vpn),
            (&[("type", "512\n")], InterfaceKind::Vpn),
            (&[], InterfaceKind::Unknown),
        ];
        for (entries, expected) in cases {
            assert_eq!(classify(entries), expected, "{entries:?}");
        }
    }

    /// Runs against the real kernel; loopback exists everywhere, including CI.
    #[tokio::test]
    async fn reads_this_computer() {
        let state = NetworkSource::default().read().await.unwrap();
        let loopback = state.interfaces.iter().find(|i| i.kind == InterfaceKind::Loopback).unwrap();
        assert_eq!(loopback.ipv4[0].network, "127.0.0.0/8");
        assert!(state.warnings.is_empty(), "{:?}", state.warnings);
    }
}
