//! Reads names, neighbors and forwarding tables. Only GET requests are ever sent.

mod session;
mod tables;

use std::{net::Ipv4Addr, time::Duration};

use netscope_application::ports::{Reading, SnmpCredential, SnmpReader, SnmpReport};
use tokio::time::timeout;

use session::{Failure, Session};

/// Big switches answer slowly, but a hanging one must not block the map.
const READ_WITHIN: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct NetworkSnmpReader;

impl SnmpReader for NetworkSnmpReader {
    async fn read(&self, ip: Ipv4Addr, credential: &SnmpCredential) -> Reading<SnmpReport> {
        let read = async {
            let mut session = Session::open((ip, 161).into(), credential).await?;
            tables::read(&mut session).await
        };
        match timeout(READ_WITHIN, read).await {
            Ok(Ok(report)) => Reading::Found(report),
            Ok(Err(Failure::NoAnswer)) => Reading::Unavailable {
                message: "No answer".into(),
                remediation: Some(
                    "Check that SNMP is on, that it allows this computer, and that the version and password match. Devices do not say which of these is wrong."
                        .into(),
                ),
            },
            Ok(Err(Failure::Refused(message))) => Reading::Unavailable { message, remediation: None },
            Err(_) => Reading::Unavailable { message: "The device took too long".into(), remediation: None },
        }
    }
}
