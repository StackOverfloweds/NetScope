//! Talks to name servers and speed test servers for the tests that a user runs.

mod dns;
mod speed;

use std::{
    net::{IpAddr, Ipv4Addr},
    time::Duration,
};

use netscope_application::{
    AppResult,
    ports::{DnsAnswer, NetworkTester},
};
use netscope_domain::{
    diagnostics::{SpeedResult, SpeedSource},
    network::NetworkInterface,
};
use tokio::{net::TcpStream, time::timeout};

pub struct SystemNetworkTester;

impl NetworkTester for SystemNetworkTester {
    async fn addresses(&self, name: &str) -> Result<Vec<IpAddr>, String> {
        let found = timeout(Duration::from_secs(8), tokio::net::lookup_host((name, 0))).await;
        match found {
            Ok(Ok(addresses)) => Ok(addresses.map(|address| address.ip()).collect()),
            Ok(Err(_)) => Err("the name is unknown, or no DNS server answers".into()),
            Err(_) => Err("no DNS server answers".into()),
        }
    }

    async fn ask_dns(&self, server: IpAddr, name: &str, timeout: Duration) -> DnsAnswer {
        dns::ask(server, name, timeout).await
    }

    async fn hostname(&self, interface: &NetworkInterface, ip: Ipv4Addr) -> Option<String> {
        dns::hostname(interface, ip).await
    }

    async fn connects(&self, ip: Ipv4Addr, port: u16, limit: Duration) -> bool {
        matches!(timeout(limit, TcpStream::connect((ip, port))).await, Ok(Ok(_)))
    }

    async fn speed(
        &self,
        source: &SpeedSource,
        report: &(impl Fn(SpeedResult) + Send + Sync),
    ) -> AppResult<()> {
        speed::measure(source, report).await
    }
}
