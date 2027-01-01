//! Runs one diagnostic test with the code of the app and prints the result as JSON, to compare it with
//! other tools:
//! `cargo run -p netscope-infrastructure --example diagnose -- '{"kind":"traceroute","target":"192.0.2.1"}'`
#![allow(clippy::unwrap_used)]

use std::{sync::Arc, time::Duration};

use netscope_application::{
    diagnostics::{DiagnosticService, Surroundings},
    network::NetworkService,
};
use netscope_domain::diagnostics::RunStatus;
use netscope_infrastructure::{
    database::{Database, SqliteDiagnosticRepository, SqliteInterfaceRepository},
    tester::SystemNetworkTester,
};
use netscope_platform::{Iperf3, SystemHostProbe, SystemNetworkProbe, SystemPathProbe};

#[tokio::main]
async fn main() {
    let mut arguments = std::env::args().skip(1);
    let request = serde_json::from_str(&arguments.next().expect("a request as JSON")).unwrap();
    let local_devices = arguments.map(|ip| ip.parse().unwrap()).collect();
    let folder = std::env::temp_dir().join(format!("netscope-diagnose-{}", std::process::id()));
    let database = Database::open(&folder.join("test.db")).await.unwrap();

    let network =
        NetworkService::new(SystemNetworkProbe::default(), SqliteInterfaceRepository::new(database.clone()));
    let snapshot = network.snapshot(None).await.unwrap();
    // Containers only have a virtual interface, which is never chosen automatically.
    let chosen = snapshot.selection.map(|selection| selection.interface_id);
    let interface = snapshot.interfaces.into_iter().find(|item| match &chosen {
        Some(id) => item.id == *id,
        None => !item.gateways.is_empty(),
    });
    let service = Arc::new(DiagnosticService::new(
        SystemHostProbe,
        SystemPathProbe::new(),
        SystemNetworkTester,
        Iperf3,
        SqliteDiagnosticRepository::new(database),
        |_| (),
    ));
    service.start(Surroundings { interface, local_devices }, request).unwrap();
    let run = loop {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let run = service.state().unwrap();
        if run.status != RunStatus::Running {
            break run;
        }
    };
    println!("{}", serde_json::to_string(&run).unwrap());
    let _ = std::fs::remove_dir_all(folder);
}
