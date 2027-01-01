//! Scan settings and the limits that keep scanning local and gentle.

use std::net::Ipv4Addr;

use ipnet::Ipv4Net;
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum DiscoveryMethod {
    Arp,
    Icmp,
    Mdns,
    Ssdp,
    Hostname,
    TcpPorts,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ScanConfig {
    pub timeout_ms: u32,
    pub retry_count: u8,
    pub concurrency: u16,
    /// Upper limit for probes sent per second, over all methods together.
    pub rate_limit_pps: u16,
    pub methods: Vec<DiscoveryMethod>,
    pub ports: Vec<u16>,
    /// Addresses or CIDR ranges that are never contacted.
    pub excludes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ScanProfile {
    pub name: String,
    pub is_builtin: bool,
    pub config: ScanConfig,
}

pub const CUSTOM_PROFILE: &str = "Custom";

const COMMON_PORTS: [u16; 30] = [
    21, 22, 23, 25, 53, 80, 110, 139, 143, 443, 445, 515, 548, 554, 631, 1883, 3000, 3306, 3389, 5000, 5432,
    5900, 6379, 8000, 8080, 8443, 9000, 9100, 32400, 62078,
];

impl ScanProfile {
    pub fn builtin() -> [Self; 3] {
        use DiscoveryMethod::{Arp, Hostname, Icmp, Mdns, Ssdp, TcpPorts};
        let profile =
            |name: &str, concurrency, rate_limit_pps, methods: &[DiscoveryMethod], ports: &[u16]| Self {
                name: name.into(),
                is_builtin: true,
                config: ScanConfig {
                    timeout_ms: 1000,
                    retry_count: 1,
                    concurrency,
                    rate_limit_pps,
                    methods: methods.to_vec(),
                    ports: ports.to_vec(),
                    excludes: vec![],
                },
            };
        [
            profile("Gentle", 16, 20, &[Arp, Icmp], &[]),
            profile("Standard", 64, 100, &[Arp, Icmp, Mdns, Ssdp, Hostname], &[]),
            profile("Detailed", 128, 300, &[Arp, Icmp, Mdns, Ssdp, Hostname, TcpPorts], &COMMON_PORTS),
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ScanRejection {
    #[error("\"{0}\" is not an IPv4 address or range such as 192.168.1.0/24")]
    NotARange(String),
    #[error("{0} is not a private network. NetScope only scans local networks")]
    Public(Ipv4Net),
    #[error("{0} has more than 65,536 addresses, which is more than NetScope scans at once")]
    TooLarge(Ipv4Net),
    #[error("{0} has {1} addresses. Confirm that you want to scan a range this large")]
    NeedsConfirmation(Ipv4Net, u32),
    #[error("Every address in the range is excluded")]
    Empty,
    #[error("{0}")]
    InvalidSetting(&'static str),
}

impl ScanConfig {
    pub fn has(&self, method: DiscoveryMethod) -> bool {
        self.methods.contains(&method)
    }

    pub fn validate(&self) -> Result<(), ScanRejection> {
        let rules = [
            ((50..=30_000).contains(&self.timeout_ms), "The timeout must be between 50 and 30,000 ms"),
            (self.retry_count <= 10, "Retries must be 10 or fewer"),
            ((1..=1024).contains(&self.concurrency), "Parallel probes must be between 1 and 1,024"),
            (
                (1..=1000).contains(&self.rate_limit_pps),
                "The rate limit must be between 1 and 1,000 per second",
            ),
            (
                self.has(DiscoveryMethod::Arp) || self.has(DiscoveryMethod::Icmp),
                "Choose ARP, ping or both to find devices",
            ),
            (
                !self.has(DiscoveryMethod::TcpPorts) || !self.ports.is_empty(),
                "List at least one port, or turn off port scanning",
            ),
            (!self.ports.contains(&0), "Port 0 cannot be scanned"),
        ];
        match rules.iter().find(|(valid, _)| !valid) {
            Some((_, message)) => Err(ScanRejection::InvalidSetting(message)),
            None => Ok(()),
        }
    }
}

const CONFIRM_BELOW_PREFIX: u8 = 22;
const SMALLEST_PREFIX: u8 = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanTarget {
    pub range: Ipv4Net,
    excludes: Vec<Ipv4Net>,
}

impl ScanTarget {
    pub fn new(range: &str, excludes: &[String], large_confirmed: bool) -> Result<Self, ScanRejection> {
        let range = parse_range(range)?;
        if !is_private(range) {
            return Err(ScanRejection::Public(range));
        }
        if range.prefix_len() < SMALLEST_PREFIX {
            return Err(ScanRejection::TooLarge(range));
        }
        if range.prefix_len() < CONFIRM_BELOW_PREFIX && !large_confirmed {
            return Err(ScanRejection::NeedsConfirmation(range, 1 << (32 - range.prefix_len())));
        }
        let excludes = excludes.iter().map(|text| parse_range(text)).collect::<Result<_, _>>()?;
        let target = Self { range, excludes };
        if target.hosts().next().is_none() {
            return Err(ScanRejection::Empty);
        }
        Ok(target)
    }

    /// Usable addresses, without the network and broadcast address.
    pub fn hosts(&self) -> impl Iterator<Item = Ipv4Addr> + '_ {
        self.range.hosts().filter(|ip| self.contains(*ip))
    }

    pub fn contains(&self, ip: Ipv4Addr) -> bool {
        self.range.contains(&ip) && !self.excludes.iter().any(|excluded| excluded.contains(&ip))
    }
}

fn parse_range(text: &str) -> Result<Ipv4Net, ScanRejection> {
    let text = text.trim();
    text.parse::<Ipv4Net>()
        .ok()
        .or_else(|| text.parse::<Ipv4Addr>().ok().map(Ipv4Net::from))
        .map(|range| range.trunc())
        .ok_or_else(|| ScanRejection::NotARange(text.to_owned()))
}

/// RFC 1918, link-local, and the shared range used by carriers and overlay VPNs.
fn is_private(range: Ipv4Net) -> bool {
    [
        ([10, 0, 0, 0], 8),
        ([172, 16, 0, 0], 12),
        ([192, 168, 0, 0], 16),
        ([169, 254, 0, 0], 16),
        ([100, 64, 0, 0], 10),
    ]
    .into_iter()
    .filter_map(|(base, prefix)| Ipv4Net::new(base.into(), prefix).ok())
    .any(|private| private.contains(&range))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ScanStatus {
    Running,
    Completed,
    Cancelled,
    Failed,
    /// NetScope closed while the scan was running.
    Interrupted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ScanSession {
    pub id: i64,
    pub network_id: i64,
    pub target: String,
    pub config: ScanConfig,
    pub status: ScanStatus,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub hosts_total: u32,
    pub hosts_probed: u32,
    pub hosts_found: u32,
    pub error: Option<String>,
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn target(range: &str, excludes: &[&str], confirmed: bool) -> Result<ScanTarget, ScanRejection> {
        let excludes: Vec<String> = excludes.iter().map(ToString::to_string).collect();
        ScanTarget::new(range, &excludes, confirmed)
    }

    #[test]
    fn lists_usable_addresses_without_exclusions() {
        let target = target("192.168.1.9/29", &["192.168.1.10", "192.168.1.12/31"], false).unwrap();
        let hosts: Vec<String> = target.hosts().map(|ip| ip.to_string()).collect();
        assert_eq!(hosts, ["192.168.1.9", "192.168.1.11", "192.168.1.14"]);
    }

    #[test]
    fn refuses_public_ranges_even_when_partly_private() {
        for range in
            ["8.8.8.8", "203.0.113.0/24", "172.0.0.0/8", "192.168.0.0/15", "0.0.0.0/0", "100.128.0.0/16"]
        {
            assert!(matches!(target(range, &[], true), Err(ScanRejection::Public(_))), "{range}");
        }
    }

    #[test]
    fn large_ranges_need_confirmation_and_huge_ones_are_refused() {
        assert!(target("10.0.0.0/22", &[], false).is_ok());
        assert!(matches!(target("10.0.0.0/21", &[], false), Err(ScanRejection::NeedsConfirmation(_, 2048))));
        assert!(target("10.0.0.0/16", &[], true).is_ok());
        assert!(matches!(target("10.0.0.0/15", &[], true), Err(ScanRejection::TooLarge(_))));
    }

    #[test]
    fn refuses_invalid_input() {
        assert!(matches!(target("fd00::/64", &[], true), Err(ScanRejection::NotARange(_))));
        assert!(matches!(target("10.0.0.0/24", &["printer"], true), Err(ScanRejection::NotARange(_))));
        assert_eq!(target("10.0.0.5", &["10.0.0.0/24"], true), Err(ScanRejection::Empty));
    }

    #[test]
    fn builtin_profiles_are_valid_and_only_detailed_scans_ports() {
        for profile in ScanProfile::builtin() {
            assert_eq!(profile.config.validate(), Ok(()));
            assert_eq!(profile.config.has(DiscoveryMethod::TcpPorts), profile.name == "Detailed");
        }
    }

    #[test]
    fn refuses_settings_that_cannot_work() {
        let [base, ..] = ScanProfile::builtin();
        for config in [
            ScanConfig { timeout_ms: 1, ..base.config.clone() },
            ScanConfig { concurrency: 0, ..base.config.clone() },
            ScanConfig { rate_limit_pps: 0, ..base.config.clone() },
            ScanConfig { methods: vec![DiscoveryMethod::Mdns], ..base.config.clone() },
            ScanConfig {
                methods: vec![DiscoveryMethod::Arp, DiscoveryMethod::TcpPorts],
                ..base.config.clone()
            },
        ] {
            assert!(config.validate().is_err(), "{config:?}");
        }
    }
}
