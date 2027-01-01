//! Tests that the user runs by hand, and what their results mean.

use std::net::{IpAddr, Ipv4Addr};

use serde::{Deserialize, Serialize};
use specta::Type;

pub const PING_COUNT: std::ops::RangeInclusive<u32> = 1..=1000;
/// Faster pings disturb the network they are meant to measure.
pub const PING_INTERVAL_MS: std::ops::RangeInclusive<u32> = 200..=10_000;
pub const LAN_SECONDS: std::ops::RangeInclusive<u32> = 1..=60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case", rename_all_fields = "camelCase", tag = "kind")]
pub enum DiagnosticRequest {
    /// Finds out where a problem is.
    Check,
    Ping {
        target: String,
        count: u32,
        interval_ms: u32,
    },
    Traceroute {
        target: String,
    },
    Dns {
        name: String,
    },
    InternetSpeed {
        source: SpeedSource,
    },
    LanSpeed {
        target: String,
        port: u16,
        seconds: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case", rename_all_fields = "camelCase", tag = "type")]
pub enum SpeedSource {
    /// Measurement Lab publishes the public address of whoever runs a test.
    MLab { accepts_publication: bool },
    /// An ndt7 server (`ws`, `wss`) or a large file (`http`, `https`).
    Own { url: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Running,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum DiagnosticResult {
    Check(CheckResult),
    Ping(PingResult),
    Traceroute(TraceResult),
    Dns(DnsResult),
    InternetSpeed(SpeedResult),
    LanSpeed(LanResult),
}

/// Times are in microseconds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PingSummary {
    pub sent: u32,
    pub received: u32,
    pub min_us: Option<u32>,
    pub avg_us: Option<u32>,
    pub max_us: Option<u32>,
    /// Average difference between one answer and the next. Needs two answers in a row.
    pub jitter_us: Option<u32>,
}

impl PingSummary {
    pub fn of(replies: &[Option<u32>]) -> Self {
        let times: Vec<u32> = replies.iter().copied().flatten().collect();
        // Across a lost answer, the difference would also contain the time that passed.
        let steps: Vec<u32> = replies
            .windows(2)
            .filter_map(|pair| match pair {
                [Some(a), Some(b)] => Some(a.abs_diff(*b)),
                _ => None,
            })
            .collect();
        Self {
            sent: count(replies),
            received: count(&times),
            min_us: times.iter().min().copied(),
            avg_us: average(&times),
            max_us: times.iter().max().copied(),
            jitter_us: average(&steps),
        }
    }
}

fn count<T>(items: &[T]) -> u32 {
    u32::try_from(items.len()).unwrap_or(u32::MAX)
}

fn average(values: &[u32]) -> Option<u32> {
    let sum: u64 = values.iter().copied().map(u64::from).sum();
    sum.checked_div(values.len() as u64).and_then(|average| u32::try_from(average).ok())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PingResult {
    pub address: Ipv4Addr,
    pub planned: u32,
    pub interval_ms: u32,
    /// In the order they were sent; `None` stayed without an answer.
    pub replies_us: Vec<Option<u32>>,
    pub summary: PingSummary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TraceResult {
    pub address: Ipv4Addr,
    pub hops: Vec<TraceHop>,
    pub reached: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TraceHop {
    pub number: u8,
    /// More than one when packets take different ways. Empty when nobody answered.
    pub routers: Vec<HopRouter>,
    /// One entry per packet; `None` stayed without an answer.
    pub times_us: Vec<Option<u32>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HopRouter {
    pub ip: Ipv4Addr,
    pub hostname: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DnsResult {
    pub name: String,
    pub servers: Vec<DnsServerResult>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DnsServerResult {
    pub server: IpAddr,
    /// A public server to compare with, not one that this network uses.
    pub is_comparison: bool,
    /// One entry per question; `None` stayed without an answer.
    pub times_us: Vec<Option<u32>>,
    pub addresses: Vec<String>,
    /// Why there is no address.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SpeedPhase {
    Connecting,
    Downloading,
    Uploading,
    Finished,
}

/// Speeds are in bits per second, as seen by this computer during this test.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SpeedResult {
    pub phase: SpeedPhase,
    pub provider: String,
    pub server: Option<String>,
    pub location: Option<String>,
    pub download_bps: Option<u64>,
    /// `None` when the server cannot measure it.
    pub upload_bps: Option<u64>,
    pub downloaded_bytes: u64,
    pub uploaded_bytes: u64,
    pub min_rtt_us: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LanResult {
    /// `None` until this direction is measured.
    pub upload: Option<LanDirection>,
    pub download: Option<LanDirection>,
    pub tool: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LanDirection {
    pub bps: u64,
    pub bytes: u64,
    /// Not reported by every system.
    pub retransmits: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CheckStepKind {
    Interface,
    Gateway,
    LocalDevice,
    Internet,
    Dns,
    OtherDns,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum StepOutcome {
    Passed,
    Failed,
    /// Not needed for the conclusion, or not possible here.
    #[default]
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CheckStep {
    pub kind: CheckStepKind,
    pub outcome: StepOutcome,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    pub steps: Vec<CheckStep>,
    /// `None` while the check is running.
    pub verdict: Option<Verdict>,
    pub gateway: Option<PingSummary>,
    pub internet: Option<PingSummary>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Healthy,
    /// Everything works, but the gateway does not answer pings.
    GatewayIgnoresPing,
    /// No cable, no WiFi, or no address on this computer.
    ThisComputer,
    /// Other devices answer, the gateway does not.
    Gateway,
    /// Nothing in the local network answers.
    LocalNetwork,
    Internet,
    /// The DNS server of this network fails, another one works.
    DnsServer,
    /// No DNS server answers, although the Internet is reachable.
    DnsBlocked,
}

/// What each step of a connection check found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Findings {
    pub interface: StepOutcome,
    pub gateway: StepOutcome,
    pub local_device: StepOutcome,
    pub internet: StepOutcome,
    pub dns: StepOutcome,
    pub other_dns: StepOutcome,
}

/// Finds the first broken part on the way from this computer to the Internet.
pub fn locate(found: Findings) -> Verdict {
    use StepOutcome::{Failed, Passed};
    if found.interface != Passed {
        return Verdict::ThisComputer;
    }
    if found.internet != Passed {
        return match (found.gateway, found.local_device) {
            (Passed, _) => Verdict::Internet,
            (_, Passed) => Verdict::Gateway,
            _ => Verdict::LocalNetwork,
        };
    }
    match (found.dns, found.other_dns) {
        (Failed, Passed) => Verdict::DnsServer,
        (Failed, _) => Verdict::DnsBlocked,
        _ if found.gateway == Failed => Verdict::GatewayIgnoresPing,
        _ => Verdict::Healthy,
    }
}

#[cfg(test)]
mod tests {
    use super::{StepOutcome::*, *};

    #[test]
    fn summarizes_answers_and_losses() {
        let summary = PingSummary::of(&[Some(1000), Some(3000), None, Some(9000), Some(8000)]);
        assert_eq!((summary.sent, summary.received), (5, 4));
        assert_eq!((summary.min_us, summary.avg_us, summary.max_us), (Some(1000), Some(5250), Some(9000)));
        // 2000 and 1000; the step across the lost answer does not count.
        assert_eq!(summary.jitter_us, Some(1500));
    }

    #[test]
    fn invents_nothing_without_answers() {
        assert_eq!(PingSummary::of(&[None, None]), PingSummary { sent: 2, ..PingSummary::default() });
        assert_eq!(PingSummary::of(&[Some(5)]).jitter_us, None);
    }

    #[test]
    fn finds_the_broken_part() {
        let found = |interface, gateway, local_device, internet, dns, other_dns| {
            locate(Findings { interface, gateway, local_device, internet, dns, other_dns })
        };
        for (verdict, expected) in [
            (found(Failed, Skipped, Skipped, Skipped, Skipped, Skipped), Verdict::ThisComputer),
            (found(Passed, Failed, Passed, Failed, Skipped, Skipped), Verdict::Gateway),
            (found(Passed, Failed, Failed, Failed, Skipped, Skipped), Verdict::LocalNetwork),
            (found(Passed, Failed, Skipped, Failed, Skipped, Skipped), Verdict::LocalNetwork),
            (found(Passed, Failed, Skipped, Passed, Passed, Skipped), Verdict::GatewayIgnoresPing),
            (found(Passed, Passed, Skipped, Failed, Skipped, Skipped), Verdict::Internet),
            (found(Passed, Passed, Skipped, Passed, Failed, Passed), Verdict::DnsServer),
            (found(Passed, Passed, Skipped, Passed, Failed, Failed), Verdict::DnsBlocked),
            (found(Passed, Failed, Skipped, Passed, Failed, Passed), Verdict::DnsServer),
            (found(Passed, Passed, Skipped, Passed, Passed, Skipped), Verdict::Healthy),
        ] {
            assert_eq!(verdict, expected);
        }
    }
}
