use std::{net::Ipv4Addr, time::Duration};

use netscope_application::ports::{HopReply, PathProbe, Reading};
use netscope_domain::{network::NetworkInterface, topology::RemoteDevice};

use super::probe;

#[derive(Default)]
pub struct SystemPathProbe;

impl SystemPathProbe {
    pub fn new() -> Self {
        Self
    }
}

impl PathProbe for SystemPathProbe {
    async fn hop(&self, source: Ipv4Addr, target: Ipv4Addr, ttl: u8, timeout: Duration) -> Option<HopReply> {
        tokio::task::spawn_blocking(move || probe::hop(source, target, ttl, timeout)).await.ok().flatten()
    }

    async fn reaches(
        &self,
        source: Ipv4Addr,
        target: Ipv4Addr,
        ttl: u8,
        timeout: Duration,
    ) -> Option<Duration> {
        self.hop(source, target, ttl, timeout)
            .await
            .filter(|reply| reply.reached_target && reply.from == target)
            .map(|reply| reply.rtt)
    }

    async fn pppoe_router(&self, source: Ipv4Addr, target: Ipv4Addr, timeout: Duration) -> Option<Ipv4Addr> {
        tokio::task::spawn_blocking(move || probe::pppoe_router(source, target, timeout)).await.ok().flatten()
    }

    async fn lldp(&self, _: &NetworkInterface) -> Reading<Vec<RemoteDevice>> {
        Reading::Unavailable {
            message: "Windows does not offer LLDP neighbors to applications without administrator rights"
                .into(),
            remediation: Some("SNMP on the switch gives the same information.".into()),
        }
    }
}
