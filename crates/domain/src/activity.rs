//! Which services the devices of a network use, derived from the names they look up.

mod services;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use specta::Type;

pub use services::{Recognized, category_of, recognize};

use crate::monitoring::HistoryRange;

pub const MINUTE_MS: i64 = 60_000;
/// Looking something up again is not needed for a while, so short silences belong to one visit.
/// What devices exchange with each other, and not with the Internet.
pub const LOCAL_NETWORK: &str = "Local network";
/// The total of a router that does not tell who used it.
pub const WHOLE_CONNECTION: &str = "Whole Internet connection";
const VISIT_GAP_MS: i64 = 10 * MINUTE_MS;
const MOST_VISITS: usize = 300;
const MOST_SERVICES: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Video,
    Social,
    Messaging,
    Music,
    Games,
    Shopping,
    Web,
    Work,
    /// Between devices of the own network.
    Local,
    /// A VPN or encrypted DNS: what follows cannot be seen.
    Hidden,
    /// What devices do on their own, without anyone opening something.
    Background,
    Unknown,
}

/// Where the looked up names come from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ActivitySource {
    /// What the gateway router tells about the traffic of all devices.
    #[default]
    Gateway,
    /// Everything that arrives at a network card of this computer.
    Capture,
    /// NetScope answers DNS requests itself.
    OwnServer,
    AdguardHome,
    PiHole,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct ActivitySettings {
    pub source: ActivitySource,
    /// Network card to read. Empty for the one in use.
    pub interface: String,
    /// Address of AdGuard Home, Pi-hole or the router. Empty for the router in use.
    pub url: String,
    pub username: String,
    pub keep_days: u32,
}

impl Default for ActivitySettings {
    fn default() -> Self {
        Self {
            source: ActivitySource::default(),
            interface: String::new(),
            url: String::new(),
            username: String::new(),
            keep_days: 7,
        }
    }
}

impl ActivitySettings {
    /// Why these settings cannot be used.
    pub fn problem(&self) -> Option<&'static str> {
        if !(1..=30).contains(&self.keep_days) {
            return Some("Keep the activity for 1 to 30 days");
        }
        // The address is stored as plain text, where a password has no place.
        if self.url.contains(['@', '?', '#']) {
            return Some("Enter the address without a user name, a password, or anything after ? or #");
        }
        if self.source == ActivitySource::Gateway
            && !self.url.is_empty()
            && self.url.parse::<std::net::Ipv4Addr>().is_err()
        {
            return Some("Enter the IP address of the router, for example 192.0.2.1");
        }
        None
    }

    pub fn needs_password(&self) -> bool {
        matches!(self.source, ActivitySource::AdguardHome | ActivitySource::PiHole)
    }
}

/// What one device asked for during one minute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityCount {
    pub client: String,
    pub device_id: Option<i64>,
    pub label: String,
    pub is_known: bool,
    /// Start of the minute.
    pub minute: i64,
    pub last_at: i64,
    /// Requests to a DNS server, or new connections.
    pub requests: u32,
    /// 0 for sources that only see requests.
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ActivityFilter {
    /// Address of a device.
    pub client: Option<String>,
    pub label: Option<String>,
    pub with_background: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ActiveDevice {
    pub client: String,
    pub device_id: Option<i64>,
    pub requests: u32,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub last_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UsedService {
    pub label: String,
    pub category: Category,
    pub requests: u32,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub last_at: i64,
    /// Requests in each step of the report.
    pub steps: Vec<u32>,
    /// Bytes in each step, in both directions.
    pub traffic: Vec<u64>,
}

/// One line of the log: a device used a service for some time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Visit {
    pub client: String,
    pub device_id: Option<i64>,
    pub label: String,
    pub category: Category,
    pub from: i64,
    pub to: i64,
    pub requests: u32,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ActivityReport {
    pub from: i64,
    pub to: i64,
    pub step_ms: i64,
    /// Requests in each step, of everything that the filter lets through.
    pub steps: Vec<u32>,
    /// Bytes in each step, in both directions.
    pub traffic: Vec<u64>,
    /// The amounts are known, and not only the requests.
    pub has_traffic: bool,
    /// All devices, whatever the filter says, so that another one can be chosen.
    pub devices: Vec<ActiveDevice>,
    /// Services of the chosen device.
    pub services: Vec<UsedService>,
    /// Newest first.
    pub visits: Vec<Visit>,
}

/// Start and step of a chart.
pub fn steps_of(range: HistoryRange, now: i64) -> (i64, i64) {
    let step = match range {
        HistoryRange::Hour => MINUTE_MS,
        HistoryRange::SixHours => 5 * MINUTE_MS,
        HistoryRange::Day => 15 * MINUTE_MS,
        _ => range.seconds() * 1000 / 84 / MINUTE_MS * MINUTE_MS,
    };
    // Whole steps, so that the bars do not move with every refresh.
    ((now - range.seconds() * 1000).div_euclid(step) * step + step, step)
}

/// Expects the counts in order of time.
pub fn report(
    counts: &[ActivityCount],
    filter: &ActivityFilter,
    range: HistoryRange,
    now: i64,
) -> ActivityReport {
    let (from, step_ms) = steps_of(range, now);
    let length = usize::try_from((now - from) / step_ms + 1).unwrap_or(1);
    let mut steps = vec![0; length];
    let mut traffic = vec![0; length];
    let has_traffic =
        counts.iter().any(|count| count.minute >= from && count.rx_bytes.saturating_add(count.tx_bytes) > 0);
    let mut devices: BTreeMap<&str, ActiveDevice> = BTreeMap::new();
    let mut services: BTreeMap<(&str, bool), UsedService> = BTreeMap::new();
    let mut open: BTreeMap<(&str, &str), Visit> = BTreeMap::new();
    let mut visits = vec![];
    for count in counts.iter().filter(|count| count.minute >= from) {
        let category = category_of(&count.label, count.is_known);
        if category == Category::Background && !filter.with_background && !has_traffic {
            continue;
        }
        let device = devices.entry(&count.client).or_insert_with(|| ActiveDevice {
            client: count.client.clone(),
            device_id: None,
            requests: 0,
            rx_bytes: 0,
            tx_bytes: 0,
            last_at: 0,
        });
        device.requests += count.requests;
        device.rx_bytes += count.rx_bytes;
        device.tx_bytes += count.tx_bytes;
        device.last_at = device.last_at.max(count.last_at);
        device.device_id = count.device_id.or(device.device_id);
        if filter.client.as_ref().is_some_and(|client| *client != count.client) {
            continue;
        }
        let step = usize::try_from((count.minute - from) / step_ms).unwrap_or(0).min(length - 1);
        let service = services.entry((&count.label, count.is_known)).or_insert_with(|| UsedService {
            label: count.label.clone(),
            category,
            requests: 0,
            rx_bytes: 0,
            tx_bytes: 0,
            last_at: 0,
            steps: vec![0; length],
            traffic: vec![0; length],
        });
        service.requests += count.requests;
        service.rx_bytes += count.rx_bytes;
        service.tx_bytes += count.tx_bytes;
        service.traffic[step] += count.rx_bytes + count.tx_bytes;
        service.last_at = service.last_at.max(count.last_at);
        service.steps[step] += count.requests;
        if filter.label.as_ref().is_some_and(|label| *label != count.label) {
            continue;
        }
        steps[step] += count.requests;
        traffic[step] += count.rx_bytes + count.tx_bytes;
        let visit = Visit {
            client: count.client.clone(),
            device_id: count.device_id,
            label: count.label.clone(),
            category,
            from: count.minute,
            to: count.last_at,
            requests: count.requests,
            rx_bytes: count.rx_bytes,
            tx_bytes: count.tx_bytes,
        };
        match open.get_mut(&(count.client.as_str(), count.label.as_str())) {
            Some(known) if count.minute - known.to <= VISIT_GAP_MS => {
                known.to = known.to.max(count.last_at);
                known.requests += count.requests;
                known.rx_bytes += count.rx_bytes;
                known.tx_bytes += count.tx_bytes;
                known.device_id = count.device_id.or(known.device_id);
            }
            Some(known) => visits.push(std::mem::replace(known, visit)),
            None => {
                open.insert((&count.client, &count.label), visit);
            }
        }
    }
    visits.extend(open.into_values());
    visits.sort_by_key(|visit| std::cmp::Reverse((visit.to, visit.from)));
    visits.truncate(MOST_VISITS);
    let mut devices: Vec<_> = devices.into_values().collect();
    devices.sort_by_key(|device| std::cmp::Reverse((device.rx_bytes + device.tx_bytes, device.requests)));
    let mut services: Vec<_> = services.into_values().collect();
    services
        .sort_by_key(|service| std::cmp::Reverse((service.rx_bytes + service.tx_bytes, service.requests)));
    services.truncate(MOST_SERVICES);
    ActivityReport {
        from,
        to: from + step_ms * length as i64,
        step_ms,
        steps,
        traffic,
        has_traffic,
        devices,
        services,
        visits,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    fn count(client: &str, label: &str, minutes_ago: i64, requests: u32) -> ActivityCount {
        let minute = NOW / MINUTE_MS * MINUTE_MS - minutes_ago * MINUTE_MS;
        ActivityCount {
            client: client.into(),
            device_id: None,
            label: label.into(),
            is_known: !label.contains('.'),
            minute,
            last_at: minute + 5_000,
            requests,
            rx_bytes: 0,
            tx_bytes: 0,
        }
    }

    fn day() -> Vec<ActivityCount> {
        vec![
            count("192.0.2.20", "YouTube", 40, 5),
            count("192.0.2.20", "YouTube", 35, 3),
            count("192.0.2.21", "TikTok", 30, 7),
            count("192.0.2.20", "Ads and statistics", 12, 50),
            count("192.0.2.20", "YouTube", 10, 2),
            count("192.0.2.20", "example.com", 0, 1),
        ]
    }

    #[test]
    fn short_silences_belong_to_one_visit() {
        let report = report(&day(), &ActivityFilter::default(), HistoryRange::Hour, NOW);
        let log: Vec<_> = report.visits.iter().map(|visit| (visit.label.as_str(), visit.requests)).collect();
        assert_eq!(log, [("example.com", 1), ("YouTube", 2), ("TikTok", 7), ("YouTube", 8)]);
        assert_eq!(report.visits[3].to - report.visits[3].from, 5 * MINUTE_MS + 5_000);
    }

    #[test]
    fn filters_leave_the_choices_in_place() {
        let client = Some("192.0.2.20".to_owned());
        let filter = ActivityFilter { client, label: Some("YouTube".into()), with_background: false };
        let report = report(&day(), &filter, HistoryRange::Hour, NOW);
        assert_eq!(report.devices.len(), 2);
        let services: Vec<_> = report.services.iter().map(|service| service.label.as_str()).collect();
        assert_eq!(services, ["YouTube", "example.com"]);
        assert_eq!(report.services[1].category, Category::Unknown);
        assert_eq!(report.steps.iter().sum::<u32>(), 10);
        assert!(report.visits.iter().all(|visit| visit.label == "YouTube"));
    }

    #[test]
    fn background_is_shown_only_on_request() {
        let filter = ActivityFilter { with_background: true, ..ActivityFilter::default() };
        let all = report(&day(), &filter, HistoryRange::Hour, NOW);
        assert_eq!(all.steps.iter().sum::<u32>(), 68);
        let usual = report(&day(), &ActivityFilter::default(), HistoryRange::Hour, NOW);
        assert_eq!(usual.steps.iter().sum::<u32>(), 18);
    }

    #[test]
    fn with_amounts_the_biggest_comes_first_and_nothing_is_left_out() {
        let mut counts = day();
        counts[2].rx_bytes = 5_000;
        counts[3].tx_bytes = 9_000;
        let report = report(&counts, &ActivityFilter::default(), HistoryRange::Hour, NOW);
        assert!(report.has_traffic);
        assert_eq!(report.services[0].label, "Ads and statistics");
        assert_eq!(report.services[1].label, "TikTok");
        assert_eq!(report.traffic.iter().sum::<u64>(), 14_000);
        assert_eq!(report.devices[0].tx_bytes, 9_000);
    }

    #[test]
    fn every_range_ends_with_the_current_step() {
        for range in [HistoryRange::Hour, HistoryRange::SixHours, HistoryRange::Day, HistoryRange::Week] {
            let report = report(&day(), &ActivityFilter::default(), range, NOW);
            assert!(report.steps.len() <= 100, "{range:?}");
            assert_eq!(
                report.steps.last(),
                report.services[0].steps.last().map(|_| &report.steps[report.steps.len() - 1])
            );
            assert!(report.to > NOW && report.to - NOW <= report.step_ms, "{range:?}");
            assert_eq!(report.steps.iter().sum::<u32>(), 18, "{range:?}");
        }
    }

    #[test]
    fn a_router_is_an_address_or_the_one_in_use() {
        let with = |url: &str| {
            ActivitySettings {
                source: ActivitySource::Gateway,
                url: url.into(),
                ..ActivitySettings::default()
            }
            .problem()
        };
        assert!(with("http://192.0.2.1").is_some());
        assert_eq!((with("192.0.2.1"), with("")), (None, None));
    }

    #[test]
    fn a_password_cannot_get_into_the_settings() {
        let with = |url: &str| {
            ActivitySettings {
                source: ActivitySource::PiHole,
                url: url.into(),
                ..ActivitySettings::default()
            }
            .problem()
        };
        assert!(with("http://user:secret@192.0.2.5").is_some());
        assert!(with("http://192.0.2.5/?auth=secret").is_some());
        assert_eq!(with("http://192.0.2.5:3000"), None);
    }
}
