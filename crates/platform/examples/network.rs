//! Prints what NetScope reads from this computer, to compare with `ip` or `ipconfig`.

use netscope_application::ports::NetworkProbe;
use netscope_domain::network::NetworkSnapshot;
use netscope_platform::SystemNetworkProbe;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let state = SystemNetworkProbe::default().read().await?.with_gateways_from_routes();
    println!("{}", serde_json::to_string_pretty(&NetworkSnapshot::new(state, None))?);
    Ok(())
}
