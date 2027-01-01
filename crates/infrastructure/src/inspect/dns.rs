use std::{
    net::{IpAddr, Ipv4Addr},
    time::Duration,
};

use hickory_resolver::{
    Resolver,
    config::{NameServerConfig, ResolveHosts, ResolverConfig},
    net::runtime::TokioRuntimeProvider,
    proto::rr::{RData, RecordType},
};
use netscope_application::ports::ScanScope;

use super::clean;

pub async fn name(scope: &ScanScope, ip: Ipv4Addr) -> Option<String> {
    let servers: Vec<_> = servers(scope).into_iter().map(NameServerConfig::udp).collect();
    if servers.is_empty() {
        return None;
    }
    let config = ResolverConfig::from_name_servers(servers);
    let mut builder = Resolver::builder_with_config(config, TokioRuntimeProvider::default());
    let options = builder.options_mut();
    options.timeout = Duration::from_secs(1);
    options.attempts = 1;
    options.use_hosts_file = ResolveHosts::Never;
    let resolver = builder.build().ok()?;

    let [a, b, c, d] = ip.octets();
    let answer = resolver.lookup(format!("{d}.{c}.{b}.{a}.in-addr.arpa."), RecordType::PTR).await.ok()?;
    answer.answers().iter().find_map(|record| match &record.data {
        RData::PTR(name) => clean(name.to_string().trim_end_matches('.')),
        _ => None,
    })
}

/// Only servers on the local network: public ones do not know these names, and asking them would
/// reveal which local addresses are in use. Home routers usually know the names they handed out.
fn servers(scope: &ScanScope) -> Vec<IpAddr> {
    let mut servers: Vec<IpAddr> = vec![];
    for server in scope.interface.dns_servers.iter().chain(&scope.interface.gateways) {
        let is_local = matches!(server, IpAddr::V4(ip) if ip.is_private() || ip.is_loopback());
        if is_local && !servers.contains(server) {
            servers.push(*server);
        }
    }
    servers
}
