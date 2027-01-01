//! Host probing with normal user rights: the kernel does the ARP work, and ICMP uses datagram sockets.

use std::{
    net::{Ipv4Addr, SocketAddr},
    num::NonZeroU32,
    sync::atomic::{AtomicU16, Ordering},
    time::{Duration, Instant},
};

use futures_util::TryStreamExt;
use netlink_packet_route::{
    AddressFamily,
    neighbour::{NeighbourAddress, NeighbourAttribute, NeighbourMessage, NeighbourState},
};
use netscope_application::ports::{Neighbor, NeighborState, ProbeSession, ScanScope};
use netscope_domain::network::ProbeWarning;
use socket2::{Domain, Protocol, Socket, Type};
use surge_ping::{Client, Config, ICMP, PingIdentifier, PingSequence};
use tokio::{net::UdpSocket, task::JoinHandle};

/// The discard port: whatever arrives there is meant to be ignored.
const DISCARD_PORT: u16 = 9;
/// Kernel times in neighbor entries count in 1/100 s.
const TICK: Duration = Duration::from_millis(10);

pub struct Session {
    interface_index: u32,
    opened: Instant,
    nudge: Option<UdpSocket>,
    icmp: Option<Client>,
    sequence: AtomicU16,
    netlink: Option<(rtnetlink::Handle, JoinHandle<()>)>,
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some((_, connection)) = &self.netlink {
            connection.abort();
        }
    }
}

impl Session {
    pub fn open(scope: &ScanScope) -> (Self, Vec<ProbeWarning>) {
        let mut warnings = vec![];
        let mut keep = |result: std::io::Result<_>, message: &str, remediation: Option<&str>| {
            result
                .inspect_err(|error| {
                    warnings.push(ProbeWarning {
                        message: format!("{message}: {error}"),
                        remediation: remediation.map(str::to_owned),
                    });
                })
                .ok()
        };
        let icmp = keep(
            icmp_client(scope),
            "Ping is not available, so only ARP is used",
            Some("Allow ping for normal users: sudo sysctl -w net.ipv4.ping_group_range=\"0 2147483647\""),
        );
        let nudge = nudge_socket(scope)
            .inspect_err(|error| tracing::warn!(%error, "ARP requests cannot be triggered"))
            .ok();
        let netlink = rtnetlink::new_connection()
            .inspect_err(|error| tracing::warn!(%error, "the neighbor table cannot be read"))
            .ok()
            .map(|(connection, handle, _)| (handle, tokio::spawn(connection)));
        let session = Self {
            interface_index: scope.interface.index,
            opened: Instant::now(),
            nudge,
            icmp,
            sequence: AtomicU16::new(0),
            netlink,
        };
        (session, warnings)
    }
}

fn icmp_client(scope: &ScanScope) -> std::io::Result<Client> {
    let mut config = Config::builder().kind(ICMP::V4).bind(SocketAddr::new(scope.source.into(), 0));
    if let Some(index) = NonZeroU32::new(scope.interface.index) {
        config = config.interface_index(index);
    }
    Client::new(&config.build())
}

fn nudge_socket(scope: &ScanScope) -> std::io::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    // Keeps probes on the chosen interface when two interfaces share a network. Old kernels refuse
    // this without root; binding the source address is then the best available.
    let _ = socket.bind_device(Some(scope.interface.name.as_bytes()));
    socket.set_nonblocking(true)?;
    socket.bind(&SocketAddr::new(scope.source.into(), 0).into())?;
    UdpSocket::from_std(socket.into())
}

impl ProbeSession for Session {
    async fn ping(&self, ip: Ipv4Addr, timeout: Duration) -> Option<Duration> {
        let client = self.icmp.as_ref()?;
        let sequence = self.sequence.fetch_add(1, Ordering::Relaxed);
        let mut pinger = client.pinger(ip.into(), PingIdentifier(std::process::id() as u16)).await;
        pinger.timeout(timeout);
        pinger.ping(PingSequence(sequence), &[0; 32]).await.ok().map(|(_, rtt)| rtt)
    }

    async fn solicit(&self, ip: Ipv4Addr) -> Option<String> {
        if let Some(socket) = &self.nudge {
            // An empty datagram is enough to make the kernel resolve the address. Errors only mean
            // that this host stays silent.
            let _ = socket.send_to(&[], (ip, DISCARD_PORT)).await;
        }
        None
    }

    async fn neighbors(&self) -> Vec<Neighbor> {
        let Some((handle, _)) = &self.netlink else { return vec![] };
        let request = handle.neighbours().get().set_address_family(AddressFamily::Inet).execute();
        let entries: Vec<NeighbourMessage> = request.try_collect().await.unwrap_or_default();
        let open_for = self.opened.elapsed();
        entries
            .iter()
            .filter(|entry| entry.header.ifindex == self.interface_index)
            .filter_map(|entry| parse(entry, open_for))
            .collect()
    }
}

fn parse(entry: &NeighbourMessage, open_for: Duration) -> Option<Neighbor> {
    let (mut ip, mut mac, mut confirmed_ago) = (None, None, Duration::MAX);
    for attribute in &entry.attributes {
        match attribute {
            NeighbourAttribute::Destination(NeighbourAddress::Inet(address)) => ip = Some(*address),
            NeighbourAttribute::LinkLayerAddress(bytes) if bytes.len() == 6 => {
                mac = Some(bytes.iter().map(|byte| format!("{byte:02x}")).collect::<Vec<_>>().join(":"));
            }
            NeighbourAttribute::CacheInfo(info) => confirmed_ago = TICK * info.confirmed,
            _ => {}
        }
    }
    let state = match entry.header.state {
        // Even "reachable" only counts when the host answered after this scan began: the kernel keeps
        // that state for a while after a device has left.
        NeighbourState::Reachable | NeighbourState::Stale | NeighbourState::Delay | NeighbourState::Probe
            if confirmed_ago <= open_for =>
        {
            NeighborState::Confirmed
        }
        NeighbourState::Reachable | NeighbourState::Stale => NeighborState::Remembered,
        NeighbourState::Incomplete | NeighbourState::Delay | NeighbourState::Probe => NeighborState::Pending,
        _ => return None,
    };
    Some(Neighbor { ip: ip?, mac, state })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use netlink_packet_route::neighbour::NeighbourCacheInfo;

    use super::*;

    fn state(state: NeighbourState, confirmed: u32) -> Option<NeighborState> {
        // The kernel sends four numbers; the first is the time since the last confirmation.
        let mut raw = confirmed.to_ne_bytes().to_vec();
        raw.resize(16, 0);
        let cache_info = NeighbourCacheInfo::parse(&raw).unwrap();
        let mut entry = NeighbourMessage::default();
        entry.header.state = state;
        entry.attributes = vec![
            NeighbourAttribute::Destination(NeighbourAddress::Inet(Ipv4Addr::new(192, 168, 1, 2))),
            NeighbourAttribute::LinkLayerAddress(vec![0, 0, 0x5e, 0, 0x53, 1]),
            NeighbourAttribute::CacheInfo(cache_info),
        ];
        let neighbor = parse(&entry, Duration::from_secs(10));
        assert!(neighbor.iter().all(|neighbor| neighbor.mac.as_deref() == Some("00:00:5e:00:53:01")));
        neighbor.map(|neighbor| neighbor.state)
    }

    #[test]
    fn remembered_hosts_are_not_reported_as_present() {
        use NeighborState::{Confirmed, Pending, Remembered};
        assert_eq!(state(NeighbourState::Stale, 6000), Some(Remembered));
        assert_eq!(state(NeighbourState::Reachable, 2000), Some(Remembered));
        assert_eq!(state(NeighbourState::Stale, 500), Some(Confirmed));
        assert_eq!(state(NeighbourState::Delay, 6000), Some(Pending));
        assert_eq!(state(NeighbourState::Reachable, 500), Some(Confirmed));
        assert_eq!(state(NeighbourState::Failed, 1), None);
        assert_eq!(state(NeighbourState::Permanent, 1), None);
    }
}
