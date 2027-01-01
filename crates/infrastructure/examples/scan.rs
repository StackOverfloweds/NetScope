//! Scans the current network from the terminal, to compare with other tools.
//!
//! Usage: cargo run -p netscope-infrastructure --example scan -- [PROFILE] [TARGET]

use std::{sync::Arc, time::Duration};

use netscope_application::{
    ports::NetworkProbe,
    scanning::{ScanRequest, ScanService},
};
use netscope_domain::{network::NetworkSnapshot, scan::ScanStatus};
use netscope_infrastructure::{
    database::{Database, SqliteScanRepository},
    inspect::NetworkInspector,
};
use netscope_platform::{SystemHostProbe, SystemNetworkProbe};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let profile = arguments.next().unwrap_or_else(|| "Standard".into());
    let target = arguments.next();

    let state = SystemNetworkProbe::default().read().await?.with_gateways_from_routes();
    let network = NetworkSnapshot::new(state, std::env::var("NETSCOPE_INTERFACE").ok().as_deref());
    let chosen = network.selection.ok_or("no network to scan")?.interface_id;
    let interface = network.interfaces.into_iter().find(|i| i.id == chosen).ok_or("interface is gone")?;

    let folder = tempfile::tempdir()?;
    let database = Database::open(&folder.path().join("scan.db")).await?;
    let service = Arc::new(ScanService::new(
        SystemHostProbe,
        NetworkInspector::new(netscope_platform::hostname()),
        SqliteScanRepository::new(database),
        |_| {},
    ));
    let request = ScanRequest { target, profile, custom: None, large_range_confirmed: false };
    service.start(interface, request).await?;
    let result = loop {
        tokio::time::sleep(Duration::from_millis(100)).await;
        match service.state() {
            Some(state) if state.scan.status != ScanStatus::Running => break state,
            _ => {}
        }
    };
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
