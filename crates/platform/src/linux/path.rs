use std::{net::Ipv4Addr, time::Duration};

use netscope_application::ports::{HopReply, PathProbe, Reading};
use netscope_domain::{
    network::{InterfaceKind, NetworkInterface},
    topology::RemoteDevice,
};

use super::{dbus::SystemBus, trace};

#[derive(Default)]
pub struct SystemPathProbe {
    bus: SystemBus,
}

impl SystemPathProbe {
    pub fn new() -> Self {
        Self::default()
    }
}

impl PathProbe for SystemPathProbe {
    async fn hop(&self, source: Ipv4Addr, target: Ipv4Addr, ttl: u8, timeout: Duration) -> Option<HopReply> {
        tokio::task::spawn_blocking(move || trace::hop(source, target, ttl, timeout))
            .await
            .ok()?
            .inspect_err(|error| tracing::warn!(%error, ttl, "a traceroute packet could not be sent"))
            .ok()
            .flatten()
    }

    async fn reaches(
        &self,
        source: Ipv4Addr,
        target: Ipv4Addr,
        ttl: u8,
        timeout: Duration,
    ) -> Option<Duration> {
        tokio::task::spawn_blocking(move || trace::reaches(source, target, ttl, timeout))
            .await
            .ok()?
            .inspect_err(|error| tracing::warn!(%error, "a ping could not be sent"))
            .ok()
            .flatten()
    }

    async fn pppoe_router(&self, source: Ipv4Addr, target: Ipv4Addr, timeout: Duration) -> Option<Ipv4Addr> {
        tokio::task::spawn_blocking(move || trace::pppoe_router(source, target, timeout))
            .await
            .ok()?
            .inspect_err(|error| tracing::info!(%error, "a full packet could not be sent"))
            .ok()
            .flatten()
    }

    async fn lldp(&self, interface: &NetworkInterface) -> Reading<Vec<RemoteDevice>> {
        let unavailable = |message: &str, remediation: Option<String>| Reading::Unavailable {
            message: message.into(),
            remediation,
        };
        if interface.kind != InterfaceKind::Ethernet {
            return unavailable("Only works on a network cable", None);
        }
        match self.bus.lldp_neighbors(&interface.name).await {
            Some(neighbors) if neighbors.is_empty() => unavailable(
                "No neighbor known to NetworkManager",
                Some(
                    "Turn it on with: nmcli connection modify <name> connection.lldp enable-rx, and reconnect. Switches announce themselves about every 30 seconds."
                        .into(),
                ),
            ),
            Some(neighbors) => Reading::Found(neighbors),
            None => unavailable("Needs NetworkManager", None),
        }
    }
}
