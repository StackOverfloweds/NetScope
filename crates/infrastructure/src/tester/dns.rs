use std::{
    net::{IpAddr, Ipv4Addr},
    time::{Duration, Instant},
};

use hickory_resolver::{
    Resolver, TokioResolver,
    config::{NameServerConfig, ResolveHosts, ResolverConfig},
    net::{DnsError, NetError, runtime::TokioRuntimeProvider},
    proto::{op::ResponseCode, rr::RecordType},
};
use netscope_application::ports::DnsAnswer;
use netscope_domain::network::NetworkInterface;

use crate::inspect;

const MOST_ADDRESSES: usize = 20;

fn resolver(server: IpAddr, timeout: Duration) -> Option<TokioResolver> {
    let config = ResolverConfig::from_name_servers(vec![NameServerConfig::udp_and_tcp(server)]);
    let mut builder = Resolver::builder_with_config(config, TokioRuntimeProvider::default());
    let options = builder.options_mut();
    options.timeout = timeout;
    options.attempts = 0;
    options.cache_size = 0;
    options.use_hosts_file = ResolveHosts::Never;
    builder.build().ok()
}

pub async fn ask(server: IpAddr, name: &str, timeout: Duration) -> DnsAnswer {
    let Some(resolver) = resolver(server, timeout) else {
        return DnsAnswer { time: None, addresses: Err("The question could not be sent".into()) };
    };
    let asked = Instant::now();
    // The final dot keeps the search domains of this computer out of it.
    let answer = resolver.lookup(format!("{name}."), RecordType::A).await;
    let time = asked.elapsed();
    match answer {
        Ok(lookup) => {
            let addresses: Vec<String> = lookup
                .answers()
                .iter()
                .filter(|record| record.record_type() == RecordType::A)
                .take(MOST_ADDRESSES)
                .map(|record| record.data.to_string())
                .collect();
            let addresses = if addresses.is_empty() {
                Err("This name has no IPv4 address".into())
            } else {
                Ok(addresses)
            };
            DnsAnswer { time: Some(time), addresses }
        }
        Err(NetError::Dns(DnsError::NoRecordsFound(answer))) => {
            let problem = match answer.response_code {
                ResponseCode::NXDomain => "This name does not exist".to_owned(),
                ResponseCode::NoError => "This name has no IPv4 address".to_owned(),
                code => format!("The server answered with an error: {code}"),
            };
            DnsAnswer { time: Some(time), addresses: Err(problem) }
        }
        Err(NetError::Dns(DnsError::ResponseCode(code))) => DnsAnswer {
            time: Some(time),
            addresses: Err(format!("The server answered with an error: {code}")),
        },
        Err(error) => {
            tracing::debug!(%error, %server, "a DNS server did not answer");
            DnsAnswer { time: None, addresses: Err("No answer".into()) }
        }
    }
}

/// The name of a router on the way. Private addresses are only asked for in the local network.
pub async fn hostname(interface: &NetworkInterface, ip: Ipv4Addr) -> Option<String> {
    inspect::reverse_name(interface, ip, !ip.is_private()).await
}
