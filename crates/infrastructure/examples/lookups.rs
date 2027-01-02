//! Prints what a source reports, to compare it with a real server:
//! `lookups own <address> <network> <upstream>`, `lookups adguard <url> <user> <password>`,
//! `lookups pihole <url> <password>`, `lookups capture <interface>`, `lookups gateway <address> <router,router> <dns>`

use netscope_application::ports::{LookupSource, Observed, SourceConfig};
use netscope_infrastructure::activity::SystemLookupSource;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if netscope_platform::run_as_helper().is_some() {
        return Ok(());
    }
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let config = match words[..] {
        ["own", address, network, upstream] => SourceConfig::OwnServer {
            address: address.parse()?,
            port: 53,
            networks: vec![network.parse()?],
            upstreams: vec![upstream.parse()?],
        },
        ["adguard", url, username, password] => SourceConfig::AdguardHome {
            url: url.into(),
            username: username.into(),
            password: password.into(),
        },
        ["capture", interface] => SourceConfig::Capture { interface: interface.into(), networks: vec![] },
        ["gateway", address, routers, dns] => SourceConfig::Gateway {
            address: address.parse()?,
            routers: routers.split(',').map(str::parse).collect::<Result<_, _>>()?,
            interface: Box::new(serde_json::from_value(serde_json::json!({
                "id": "", "index": 0, "name": "", "kind": "ethernet", "status": "up", "ipv4": [], "ipv6": [],
                "gateways": [], "dnsServers": [dns], "dhcp": "unknown"
            }))?),
            networks: vec![],
        },
        ["pihole", url, password] => SourceConfig::PiHole { url: url.into(), password: password.into() },
        _ => return Err("see the top of this file".into()),
    };
    let source = SystemLookupSource {
        capture: std::sync::Arc::new(netscope_platform::SystemCapture),
        dns_port: std::sync::Arc::new(netscope_platform::SystemDnsPort),
    };
    let mut lookups = source.open(config).await.map_err(|error| format!("{error:?}"))?;
    println!("ready");
    while let Some(found) = lookups.recv().await {
        match found {
            Ok(Observed::Traffic { uses, missed, gateways }) => {
                uses.iter().for_each(|u| {
                    println!(
                        "{} {} +{} rx {} tx {}",
                        u.client, u.label.label, u.connections, u.rx_bytes, u.tx_bytes
                    )
                });
                for status in gateways {
                    println!("gateway {status:?}");
                }
                if missed > 0 {
                    println!("missed {missed}");
                }
            }
            Ok(Observed::Lookups(found)) => {
                found.iter().for_each(|lookup| println!("{} {}", lookup.client, lookup.name))
            }
            Err(error) => println!("trouble: {error:?}"),
        }
    }
    Ok(())
}
