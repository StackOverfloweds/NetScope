//! Reads one device over SNMP, to compare with `snmpwalk`.
//!
//! Usage: cargo run -p netscope-infrastructure --example snmp -- ADDRESS
//! The credential is read as JSON from `NETSCOPE_SNMP`, by default `{"version":"v2c","community":"public"}`.

use netscope_application::ports::{Reading, SnmpReader};
use netscope_infrastructure::snmp::NetworkSnmpReader;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let address = std::env::args().nth(1).ok_or("missing address")?.parse()?;
    let credential = std::env::var("NETSCOPE_SNMP")
        .unwrap_or_else(|_| r#"{"version":"v2c","community":"public"}"#.to_owned());
    match NetworkSnmpReader.read(address, &serde_json::from_str(&credential)?).await {
        Reading::Found(report) => println!("{report:#?}"),
        Reading::Unavailable { message, .. } => return Err(message.into()),
    }
    Ok(())
}
