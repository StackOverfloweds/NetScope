use netdev::prelude::InterfaceType;
use netscope_application::{AppError, AppResult, ErrorCode};
use netscope_domain::network::{InterfaceKind, NetworkState, ProbeWarning};

use super::{routes, wifi};
use crate::interface::from_netdev;

#[derive(Default)]
pub struct NetworkSource;

impl NetworkSource {
    pub async fn read(&self) -> AppResult<NetworkState> {
        // Every call below blocks, so none of it may run on the async workers.
        tokio::task::spawn_blocking(read).await.map_err(|error| {
            AppError::new(
                ErrorCode::NetworkProbeFailed,
                format!("Network interfaces could not be read: {error}"),
            )
        })
    }
}

fn read() -> NetworkState {
    let mut warnings = vec![];
    let mut interfaces: Vec<_> =
        netdev::get_interfaces().iter().map(|source| from_netdev(source, kind(source))).collect();
    if interfaces.iter().any(|interface| interface.kind == InterfaceKind::Wifi) {
        match wifi::read() {
            Ok(connections) => {
                for (guid, info) in connections {
                    if let Some(interface) =
                        interfaces.iter_mut().find(|interface| interface.id.eq_ignore_ascii_case(&guid))
                    {
                        interface.wifi = Some(info);
                    }
                }
            }
            Err(warning) => warnings.push(warning),
        }
    }
    interfaces.sort_by_key(|interface| interface.index);

    let mut routes = routes::read().unwrap_or_else(|code| {
        warnings.push(ProbeWarning {
            message: format!("The routing table could not be read (Windows error {code})"),
            remediation: None,
        });
        vec![]
    });
    for route in &mut routes {
        route.interface_name =
            interfaces.iter().find(|i| i.index == route.interface_index).map(|i| i.name.clone());
    }
    NetworkState { interfaces, routes, warnings }
}

fn kind(source: &netdev::Interface) -> InterfaceKind {
    match source.if_type {
        InterfaceType::Loopback => InterfaceKind::Loopback,
        InterfaceType::Tunnel | InterfaceType::Ppp | InterfaceType::ProprietaryVirtual => InterfaceKind::Vpn,
        _ if !source.is_physical() => InterfaceKind::Virtual,
        InterfaceType::Wireless80211 => InterfaceKind::Wifi,
        InterfaceType::Ethernet | InterfaceType::GigabitEthernet => InterfaceKind::Ethernet,
        _ => InterfaceKind::Unknown,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Runs against the real OS, including on CI.
    #[tokio::test]
    async fn reads_this_computer() {
        let state = NetworkSource.read().await.unwrap();
        let loopback = state.interfaces.iter().find(|i| i.kind == InterfaceKind::Loopback).unwrap();
        assert_eq!(loopback.ipv4[0].network, "127.0.0.0/8");
        assert!(state.routes.iter().any(|route| route.is_default()), "no default route: {:?}", state.routes);
    }
}
