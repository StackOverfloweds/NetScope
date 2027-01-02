//! Prints what a source reports, to compare it with a real server:
//! `lookups own <address> <network> <upstream>`, `lookups adguard <url> <user> <password>`,
//! `lookups pihole <url> <password>`

use netscope_application::ports::{LookupSource, SourceConfig};
use netscope_infrastructure::activity::DnsLookupSource;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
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
        ["pihole", url, password] => SourceConfig::PiHole { url: url.into(), password: password.into() },
        _ => return Err("see the top of this file".into()),
    };
    let mut lookups = DnsLookupSource.open(config).await.map_err(|error| format!("{error:?}"))?;
    println!("ready");
    while let Some(found) = lookups.recv().await {
        match found {
            Ok(found) => found.iter().for_each(|lookup| println!("{} {}", lookup.client, lookup.name)),
            Err(error) => println!("trouble: {error:?}"),
        }
    }
    Ok(())
}
