//! What is watched over time, and how good a connection is.

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::diagnostics::PingSummary;

pub const INTERVAL_SECONDS: std::ops::RangeInclusive<u32> = 2..=3600;
pub const KEEP_DAYS: std::ops::RangeInclusive<u32> = 7..=730;
pub const MOST_DEVICES: usize = 50;

/// Highest value for each rating; anything above `poor` is critical.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    pub excellent: u32,
    pub good: u32,
    pub fair: u32,
    pub poor: u32,
}

impl Limits {
    const fn new(excellent: u32, good: u32, fair: u32, poor: u32) -> Self {
        Self { excellent, good, fair, poor }
    }

    fn steps(&self) -> [(f64, f64); 5] {
        let [excellent, good, fair, poor] = [self.excellent, self.good, self.fair, self.poor].map(f64::from);
        [(excellent, 90.0), (good, 75.0), (fair, 50.0), (poor, 25.0), (poor * 2.0, 0.0)]
    }

    pub fn are_rising(&self) -> bool {
        0 < self.excellent && self.excellent < self.good && self.good < self.fair && self.fair < self.poor
    }

    /// 100 for nothing at all, and the lower edge of a rating exactly at its limit.
    fn score(&self, value: f64) -> f64 {
        let (mut from, mut high) = (0.0, 100.0);
        for (limit, low) in self.steps() {
            if value <= limit {
                return high - (high - low) * (value - from) / (limit - from);
            }
            (from, high) = (limit, low);
        }
        0.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct MonitoringSettings {
    pub interval_seconds: u32,
    /// Start as soon as the app opens.
    pub starts_automatically: bool,
    /// Ask 1.1.1.1 or 8.8.8.8. Off for networks that are meant to have no Internet.
    pub checks_internet: bool,
    pub latency_ms: Limits,
    pub jitter_ms: Limits,
    pub loss_percent: Limits,
    /// What the user pays for. Without it, speed tests have nothing to be compared with.
    pub expected_download_mbps: Option<u32>,
    /// Older history is deleted.
    pub keep_days: u32,
}

impl Default for MonitoringSettings {
    fn default() -> Self {
        Self {
            interval_seconds: 5,
            starts_automatically: false,
            checks_internet: true,
            latency_ms: Limits::new(30, 60, 120, 250),
            jitter_ms: Limits::new(5, 15, 30, 60),
            loss_percent: Limits::new(1, 3, 6, 15),
            expected_download_mbps: None,
            keep_days: 365,
        }
    }
}

impl MonitoringSettings {
    /// What is wrong, in words for the user.
    pub fn problem(&self) -> Option<&'static str> {
        if !INTERVAL_SECONDS.contains(&self.interval_seconds) {
            Some("Check every 2 seconds to 1 hour")
        } else if !KEEP_DAYS.contains(&self.keep_days) {
            Some("Keep the history for 7 to 730 days")
        } else if ![self.latency_ms, self.jitter_ms, self.loss_percent].iter().all(Limits::are_rising) {
            Some("Each limit must be higher than the one before, and above zero")
        } else if self.expected_download_mbps == Some(0) {
            Some("The expected download speed must be above zero")
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum TargetKind {
    Interface,
    Gateway,
    Internet,
    Dns,
    Device,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Rating {
    Critical,
    Poor,
    Fair,
    Good,
    Excellent,
}

impl Rating {
    fn of(score: f64) -> Self {
        match score {
            90.0.. => Self::Excellent,
            75.0.. => Self::Good,
            50.0.. => Self::Fair,
            25.0.. => Self::Poor,
            _ => Self::Critical,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum HealthFactorKind {
    Availability,
    Latency,
    Jitter,
    PacketLoss,
    Download,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HealthFactor {
    pub kind: HealthFactorKind,
    pub rating: Rating,
    pub score: u32,
    /// The measured value, in words.
    pub detail: String,
}

/// A connection is as good as its weakest part, so the lowest factor decides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Health {
    pub score: u32,
    pub rating: Rating,
    pub factors: Vec<HealthFactor>,
}

/// `None` means that it was not tested or is not known, which never lowers the score.
#[derive(Debug, Clone, Default)]
pub struct HealthInput {
    pub interface_up: Option<bool>,
    pub gateway_up: Option<bool>,
    pub internet_up: Option<bool>,
    pub dns_up: Option<bool>,
    /// Pings to the Internet, or to the gateway when the Internet is not checked.
    pub quality: Option<PingSummary>,
    pub download_bps: Option<u64>,
}

fn milliseconds_text(value: f64) -> String {
    if value < 0.1 { "< 0.1 ms".into() } else { format!("{value:.1} ms") }
}

pub fn assess(input: &HealthInput, settings: &MonitoringSettings) -> Option<Health> {
    let mut factors = vec![];
    let mut add = |kind, score: f64, detail: String| {
        factors.push(HealthFactor { kind, rating: Rating::of(score), score: score as u32, detail });
    };
    let parts = [
        ("The network interface", input.interface_up),
        ("The gateway", input.gateway_up),
        ("The Internet", input.internet_up),
        ("DNS", input.dns_up),
    ];
    if let Some((name, _)) = parts.iter().find(|(_, up)| *up == Some(false)) {
        add(HealthFactorKind::Availability, 0.0, format!("{name} is not available"));
    } else if parts.iter().any(|(_, up)| *up == Some(true)) {
        add(HealthFactorKind::Availability, 100.0, "Everything that is checked is available".into());
    }
    if let Some(quality) = input.quality.as_ref().filter(|quality| quality.sent > 0) {
        let milliseconds = |micros: u32| f64::from(micros) / 1000.0;
        if let Some(value) = quality.avg_us.map(milliseconds) {
            add(HealthFactorKind::Latency, settings.latency_ms.score(value), milliseconds_text(value));
        }
        if let Some(value) = quality.jitter_us.map(milliseconds) {
            add(HealthFactorKind::Jitter, settings.jitter_ms.score(value), milliseconds_text(value));
        }
        let loss = f64::from(quality.sent - quality.received) * 100.0 / f64::from(quality.sent);
        add(HealthFactorKind::PacketLoss, settings.loss_percent.score(loss), format!("{loss:.1}%"));
    }
    if let (Some(bps), Some(expected)) = (input.download_bps, settings.expected_download_mbps) {
        let measured = bps as f64 / 1e6;
        let share = (measured / f64::from(expected)).min(1.0) * 100.0;
        let detail = format!("{measured:.0} of {expected} Mbit/s in the last speed test");
        add(HealthFactorKind::Download, share, detail);
    }
    let weakest = factors.iter().min_by_key(|factor| factor.score)?;
    Some(Health { score: weakest.score, rating: weakest.rating, factors: factors.clone() })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum MonitorStatus {
    Stopped,
    Running,
    Paused,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TargetState {
    pub kind: TargetKind,
    pub device_id: Option<i64>,
    /// An IP address, or the name of the interface.
    pub address: String,
    /// `None` while it is not known, for example right after the start.
    pub is_up: Option<bool>,
    pub since: Option<i64>,
    pub last_us: Option<u32>,
    /// The last few minutes.
    pub summary: PingSummary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MonitorEvent {
    pub is_recovery: bool,
    pub target: TargetKind,
    pub device_id: Option<i64>,
    pub address: String,
    pub occurred_at: i64,
    /// How long the outage took, once it is over and if its start was seen.
    pub lasted_ms: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum HistoryRange {
    Hour,
    SixHours,
    Day,
    Week,
    Month,
    Year,
}

impl HistoryRange {
    pub fn seconds(self) -> i64 {
        match self {
            Self::Hour => 3600,
            Self::SixHours => 6 * 3600,
            Self::Day => 24 * 3600,
            Self::Week => 7 * 24 * 3600,
            Self::Month => 30 * 24 * 3600,
            Self::Year => 365 * 24 * 3600,
        }
    }
}

/// One point of a chart. Everything is `None` where nothing was measured.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPoint {
    pub at: i64,
    pub latency_us: Option<f64>,
    pub max_latency_us: Option<f64>,
    pub loss_percent: Option<f64>,
    pub rx_bps: Option<f64>,
    pub tx_bps: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct History {
    pub from: i64,
    pub to: i64,
    pub step_ms: i64,
    /// Steps without a measurement are left out.
    pub points: Vec<HistoryPoint>,
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn quality(avg_us: u32, jitter_us: u32, received: u32) -> PingSummary {
        PingSummary {
            sent: 100,
            received,
            avg_us: Some(avg_us),
            jitter_us: Some(jitter_us),
            ..PingSummary::default()
        }
    }

    fn rate(input: HealthInput) -> (u32, Rating) {
        let health = assess(&input, &MonitoringSettings::default()).unwrap();
        (health.score, health.rating)
    }

    #[test]
    fn the_weakest_part_decides() {
        let up = HealthInput { gateway_up: Some(true), ..HealthInput::default() };
        let with = |quality| HealthInput { quality: Some(quality), ..up.clone() };
        assert_eq!(rate(up.clone()), (100, Rating::Excellent));
        assert_eq!(rate(with(quality(30_000, 1000, 100))), (90, Rating::Excellent));
        assert_eq!(rate(with(quality(30_000, 15_000, 100))), (75, Rating::Good));
        assert_eq!(rate(with(quality(1000, 1000, 94))), (50, Rating::Fair));
        assert_eq!(rate(with(quality(300_000, 1000, 100))).1, Rating::Critical);
        assert_eq!(rate(HealthInput { internet_up: Some(false), ..with(quality(1, 1, 100)) }).0, 0);
    }

    #[test]
    fn limits_are_up_to_the_user() {
        let slow = HealthInput { quality: Some(quality(300_000, 1000, 100)), ..HealthInput::default() };
        let satellite =
            MonitoringSettings { latency_ms: Limits::new(600, 700, 800, 900), ..Default::default() };
        assert_eq!(assess(&slow, &satellite).unwrap().rating, Rating::Excellent);
    }

    #[test]
    fn a_speed_test_only_counts_against_an_expected_speed() {
        let input = HealthInput { download_bps: Some(40_000_000), ..HealthInput::default() };
        assert_eq!(assess(&input, &MonitoringSettings::default()), None);
        let paid = MonitoringSettings { expected_download_mbps: Some(100), ..Default::default() };
        assert_eq!(assess(&input, &paid).unwrap().rating, Rating::Poor);
    }

    #[test]
    fn says_what_is_wrong_with_settings() {
        assert_eq!(MonitoringSettings::default().problem(), None);
        let wrong = MonitoringSettings { jitter_ms: Limits::new(5, 5, 30, 60), ..Default::default() };
        assert!(wrong.problem().is_some());
        assert!(MonitoringSettings { interval_seconds: 1, ..Default::default() }.problem().is_some());
    }
}
