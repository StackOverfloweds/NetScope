//! Runs the iperf3 program, if it is installed.

use std::{net::Ipv4Addr, process::Stdio, time::Duration};

use netscope_application::{AppError, AppResult, ErrorCode, ports::LanSpeedMeter};
use netscope_domain::diagnostics::LanDirection;
use serde::Deserialize;
use tokio::{process::Command, time::timeout};

/// Time for connecting and exchanging results, on top of the test itself.
const EXTRA: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct Iperf3;

fn command() -> Command {
    let mut command = Command::new("iperf3");
    command.stdin(Stdio::null()).stderr(Stdio::null()).stdout(Stdio::piped()).kill_on_drop(true);
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

impl LanSpeedMeter for Iperf3 {
    async fn version(&self) -> Option<String> {
        let output = timeout(Duration::from_secs(3), command().arg("--version").output()).await.ok()?.ok()?;
        let text = String::from_utf8_lossy(&output.stdout);
        let name: Vec<&str> = text.lines().next()?.split_whitespace().take(2).collect();
        (name.first() == Some(&"iperf")).then(|| name.join(" "))
    }

    async fn measure(
        &self,
        ip: Ipv4Addr,
        port: u16,
        seconds: u32,
        is_download: bool,
    ) -> AppResult<LanDirection> {
        let mut command = command();
        command.args(["--json", "--connect-timeout", "5000", "--client"]).arg(ip.to_string());
        command.arg("--port").arg(port.to_string()).arg("--time").arg(seconds.to_string());
        if is_download {
            command.arg("--reverse");
        }
        let limit = Duration::from_secs(seconds.into()) + EXTRA;
        let output = match timeout(limit, command.output()).await {
            Ok(Ok(output)) => output.stdout,
            Ok(Err(error)) => return Err(failed(&format!("iperf3 could not be started: {error}"))),
            Err(_) => return Err(failed("iperf3 took too long")),
        };
        parse(&output)
    }
}

fn failed(message: &str) -> AppError {
    AppError::new(ErrorCode::DiagnosticFailed, message).with_remediation(
        "Run \"iperf3 -s\" on the other device, and allow its port in the firewall there. One test at a time is possible.",
    )
}

#[derive(Deserialize)]
struct Output {
    error: Option<String>,
    end: Option<End>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct End {
    sum_sent: Option<Sum>,
    sum_received: Option<Sum>,
}

#[derive(Deserialize)]
struct Sum {
    bytes: f64,
    bits_per_second: f64,
    retransmits: Option<u64>,
}

fn parse(json: &[u8]) -> AppResult<LanDirection> {
    let output: Output =
        serde_json::from_slice(json).map_err(|_| failed("The answer of iperf3 could not be read"))?;
    if let Some(error) = output.error {
        return Err(failed(&format!("iperf3: {error}")));
    }
    let end = output.end.unwrap_or_default();
    let retransmits = end.sum_sent.and_then(|sum| sum.retransmits);
    // What arrived counts, not what was sent.
    let received = end.sum_received.ok_or_else(|| failed("iperf3 reported no result"))?;
    Ok(LanDirection { bps: received.bits_per_second as u64, bytes: received.bytes as u64, retransmits })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_arrived() {
        let json =
            br#"{"start":{},"end":{"sum_sent":{"bytes":1300,"bits_per_second":10400.5,"retransmits":3},
            "sum_received":{"bytes":1250,"bits_per_second":10000.9}}}"#;
        assert_eq!(parse(json).unwrap(), LanDirection { bps: 10000, bytes: 1250, retransmits: Some(3) });
    }

    #[test]
    fn passes_on_the_reason_of_a_failure() {
        let error =
            parse(br#"{"start":{},"end":{},"error":"unable to connect: Connection refused"}"#).unwrap_err();
        assert!(error.message.contains("Connection refused"));
        assert!(parse(b"").is_err());
    }
}
