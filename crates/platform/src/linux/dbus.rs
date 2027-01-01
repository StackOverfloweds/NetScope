//! Optional details from systemd-resolved and NetworkManager. Every failure means "not available",
//! because distributions differ in which of these services they run.

use std::{collections::HashMap, net::IpAddr, time::Duration};

use netscope_domain::{
    network::WifiInfo,
    topology::{RemoteDevice, role_from_capabilities},
};
use tokio::{sync::OnceCell, time::timeout};
use zbus::{Connection, OwnedObjectPath, Proxy, export::serde::de::DeserializeOwned, proxy::CacheProperties};

const ANSWER_WITHIN: Duration = Duration::from_secs(1);
const NETWORK_MANAGER: &str = "org.freedesktop.NetworkManager";
use zbus::OwnedVariant;

const LONGEST_TEXT: usize = 120;
const AF_INET6: i32 = 10;

#[derive(Default)]
pub struct SystemBus {
    connection: OnceCell<Connection>,
}

#[derive(Default)]
pub struct NetworkManagerDetails {
    pub uses_dhcp: Option<bool>,
    pub wifi: Option<WifiInfo>,
}

pub struct ResolvedDns {
    /// Interface index (0 is global) and server.
    servers: Vec<(u32, IpAddr)>,
}

impl ResolvedDns {
    pub fn for_interface(&self, index: u32, is_default: bool) -> Vec<IpAddr> {
        let of = |wanted: u32| -> Vec<IpAddr> {
            self.servers.iter().filter(|(index, _)| *index == wanted).map(|(_, server)| *server).collect()
        };
        let own = of(index);
        if own.is_empty() && is_default { of(0) } else { own }
    }
}

/// The address systemd-resolved listens on, which says nothing about the real servers.
pub fn is_local_stub(server: &IpAddr) -> bool {
    matches!(server, IpAddr::V4(v4) if v4.octets()[..3] == [127, 0, 0] && matches!(v4.octets()[3], 53 | 54))
}

impl SystemBus {
    async fn connection(&self) -> Option<&Connection> {
        self.connection
            .get_or_try_init(|| async {
                timeout(ANSWER_WITHIN, Connection::system()).await.map_err(|_| ())?.map_err(|_| ())
            })
            .await
            .ok()
    }

    async fn proxy<'a>(
        &self,
        service: &'static str,
        path: impl Into<String>,
        interface: &'static str,
    ) -> Option<Proxy<'a>> {
        zbus::proxy::Builder::new(self.connection().await?)
            .destination(service)
            .path(path.into())
            .interface(interface)
            .cache_properties(CacheProperties::No)
            .build()
            .await
            .ok()
    }

    /// `None` when systemd-resolved is not in use.
    pub async fn dns_servers(&self) -> Option<ResolvedDns> {
        let servers = timeout(ANSWER_WITHIN, async {
            let proxy = self
                .proxy(
                    "org.freedesktop.resolve1",
                    "/org/freedesktop/resolve1",
                    "org.freedesktop.resolve1.Manager",
                )
                .await?;
            property::<Vec<(i32, i32, Vec<u8>)>>(&proxy, "DNS").await
        })
        .await
        .ok()??;
        let servers: Vec<_> = servers
            .into_iter()
            .filter_map(|(index, family, bytes)| Some((u32::try_from(index).ok()?, address(family, &bytes)?)))
            .collect();
        (!servers.is_empty()).then_some(ResolvedDns { servers })
    }

    pub async fn network_manager_details(&self, interface: &str) -> Option<NetworkManagerDetails> {
        timeout(ANSWER_WITHIN, self.read_network_manager(interface)).await.ok()?
    }

    async fn read_network_manager(&self, interface: &str) -> Option<NetworkManagerDetails> {
        let manager = self.proxy(NETWORK_MANAGER, "/org/freedesktop/NetworkManager", NETWORK_MANAGER).await?;
        let path: OwnedObjectPath = manager.call("GetDeviceByIpIface", &(interface,)).await.ok()?;
        let device =
            self.proxy(NETWORK_MANAGER, path.as_str(), "org.freedesktop.NetworkManager.Device").await?;
        // NetworkManager knows nothing about the addressing of devices it does not manage.
        let uses_dhcp = if property::<bool>(&device, "Managed").await? {
            property::<OwnedObjectPath>(&device, "Dhcp4Config").await.map(|config| config.as_str() != "/")
        } else {
            None
        };
        Some(NetworkManagerDetails { uses_dhcp, wifi: self.read_access_point(path.as_str()).await })
    }

    /// Neighbors that announced themselves on a cable. `None` without NetworkManager.
    pub async fn lldp_neighbors(&self, interface: &str) -> Option<Vec<RemoteDevice>> {
        timeout(ANSWER_WITHIN, async {
            let manager =
                self.proxy(NETWORK_MANAGER, "/org/freedesktop/NetworkManager", NETWORK_MANAGER).await?;
            let path: OwnedObjectPath = manager.call("GetDeviceByIpIface", &(interface,)).await.ok()?;
            let device =
                self.proxy(NETWORK_MANAGER, path.as_str(), "org.freedesktop.NetworkManager.Device").await?;
            let neighbors = property::<Vec<HashMap<String, OwnedVariant>>>(&device, "LldpNeighbors").await?;
            Some(neighbors.iter().filter_map(lldp_neighbor).collect())
        })
        .await
        .ok()?
    }

    async fn read_access_point(&self, device: &str) -> Option<WifiInfo> {
        let wireless =
            self.proxy(NETWORK_MANAGER, device, "org.freedesktop.NetworkManager.Device.Wireless").await?;
        let path = property::<OwnedObjectPath>(&wireless, "ActiveAccessPoint").await?;
        if path.as_str() == "/" {
            return None;
        }
        let point =
            self.proxy(NETWORK_MANAGER, path.as_str(), "org.freedesktop.NetworkManager.AccessPoint").await?;
        Some(WifiInfo {
            ssid: property::<Vec<u8>>(&point, "Ssid")
                .await
                .filter(|ssid| !ssid.is_empty())
                .map(|ssid| String::from_utf8_lossy(&ssid).into_owned()),
            bssid: property::<String>(&point, "HwAddress").await.map(|mac| mac.to_lowercase()),
            signal_percent: property::<u8>(&point, "Strength").await,
            frequency_mhz: property::<u32>(&point, "Frequency").await.filter(|frequency| *frequency > 0),
        })
    }
}

/// Identifier types of IEEE 802.1AB.
const CHASSIS_IS_MAC: u32 = 4;

fn lldp_neighbor(neighbor: &HashMap<String, OwnedVariant>) -> Option<RemoteDevice> {
    let text = |key: &str| {
        let text = <&str>::try_from(neighbor.get(key)?).ok()?;
        let text: String = text.chars().filter(|c| !c.is_control()).take(LONGEST_TEXT).collect();
        Some(text).filter(|text| !text.is_empty())
    };
    let number = |key: &str| neighbor.get(key).and_then(|value| u32::try_from(value).ok());
    let chassis = text("chassis-id")?;
    let is_mac = number("chassis-id-type") == Some(CHASSIS_IS_MAC);
    Some(RemoteDevice {
        mac: is_mac.then(|| chassis.to_lowercase()),
        ip: None,
        name: text("system-name").or_else(|| (!is_mac).then_some(chassis)),
        port: text("port-id"),
        category: role_from_capabilities(
            number("system-capabilities").and_then(|bits| u16::try_from(bits).ok()).unwrap_or_default(),
        ),
    })
}

async fn property<T>(proxy: &Proxy<'_>, name: &str) -> Option<T>
where
    T: zbus::Type + DeserializeOwned,
{
    proxy.get_property(name).await.ok()
}

fn address(family: i32, bytes: &[u8]) -> Option<IpAddr> {
    if family == AF_INET6 {
        <[u8; 16]>::try_from(bytes).ok().map(IpAddr::from)
    } else {
        <[u8; 4]>::try_from(bytes).ok().map(IpAddr::from)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn global_dns_is_used_only_by_the_default_interface() {
        let dns = ResolvedDns {
            servers: vec![(0, "192.0.2.53".parse().unwrap()), (4, "198.51.100.53".parse().unwrap())],
        };
        assert_eq!(dns.for_interface(3, true), ["192.0.2.53".parse::<IpAddr>().unwrap()]);
        assert!(dns.for_interface(3, false).is_empty());
        assert_eq!(dns.for_interface(4, true), ["198.51.100.53".parse::<IpAddr>().unwrap()]);
    }

    #[test]
    fn reads_a_switch_that_announced_itself() {
        use netscope_domain::device::DeviceCategory;
        let neighbor: HashMap<String, OwnedVariant> = [
            ("chassis-id-type".to_owned(), OwnedVariant::from(4_u32)),
            ("chassis-id".to_owned(), zbus::Str::from("00:00:5E:00:53:01").into()),
            ("port-id".to_owned(), zbus::Str::from("ge-0/0/7").into()),
            ("system-name".to_owned(), zbus::Str::from("sw\u{1b}1").into()),
            ("system-capabilities".to_owned(), OwnedVariant::from(0b100_u32)),
        ]
        .into();
        let remote = lldp_neighbor(&neighbor).unwrap();
        assert_eq!(remote.mac.as_deref(), Some("00:00:5e:00:53:01"));
        assert_eq!((remote.name.as_deref(), remote.port.as_deref()), (Some("sw1"), Some("ge-0/0/7")));
        assert_eq!(remote.category, DeviceCategory::Switch);
        assert!(lldp_neighbor(&HashMap::new()).is_none());
    }

    #[test]
    fn recognises_the_resolved_stub() {
        assert!(is_local_stub(&"127.0.0.53".parse().unwrap()));
        // A resolver the user runs locally is a real answer.
        assert!(!is_local_stub(&"127.0.0.1".parse().unwrap()));
    }
}
