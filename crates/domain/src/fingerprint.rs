//! Device category from several independent hints. Anything uncertain stays `Unknown`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::device::{DeviceCategory, HostObservation, OpenPort, ServiceSource, is_randomized_mac};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    /// The routing table of this computer, or the device describing its own role.
    Explicit,
    Service,
    Ports,
    Hostname,
    Vendor,
    Mac,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    pub kind: EvidenceKind,
    pub category: DeviceCategory,
    pub points: u8,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classification {
    pub category: DeviceCategory,
    pub score: u8,
    /// Every hint found, including those that were not enough.
    pub evidence: Vec<Evidence>,
}

const ENOUGH_POINTS: u32 = 60;
const ENOUGH_KINDS: usize = 2;

pub fn classify(host: &HostObservation, is_default_gateway: bool) -> Classification {
    let mut evidence = collect(host, is_default_gateway);
    evidence.sort_by_key(|item| (item.kind, std::cmp::Reverse(item.points)));

    if is_default_gateway {
        return Classification { category: DeviceCategory::Gateway, score: 100, evidence };
    }
    let mut totals: BTreeMap<DeviceCategory, (u32, BTreeSet<EvidenceKind>)> = BTreeMap::new();
    for item in &evidence {
        let (points, kinds) = totals.entry(item.category).or_default();
        *points += u32::from(item.points);
        kinds.insert(item.kind);
    }
    let mut ranked: Vec<_> = totals
        .into_iter()
        .filter(|(_, (points, kinds))| {
            kinds.contains(&EvidenceKind::Explicit)
                || (*points >= ENOUGH_POINTS && kinds.len() >= ENOUGH_KINDS)
        })
        .map(|(category, (points, _))| (category, points))
        .collect();
    ranked.sort_by_key(|(_, points)| std::cmp::Reverse(*points));
    match ranked[..] {
        // A tie means the hints contradict each other.
        [(_, first), (_, second), ..] if first == second => {
            Classification { category: DeviceCategory::Unknown, score: 0, evidence }
        }
        [(category, points), ..] => {
            Classification { category, score: u8::try_from(points.min(100)).unwrap_or(100), evidence }
        }
        [] => Classification { category: DeviceCategory::Unknown, score: 0, evidence },
    }
}

fn collect(host: &HostObservation, is_default_gateway: bool) -> Vec<Evidence> {
    use DeviceCategory as C;
    use EvidenceKind as K;

    let mut found = vec![];
    let mut add =
        |kind, category, points, text: String| found.push(Evidence { kind, category, points, text });

    if is_default_gateway {
        add(K::Explicit, C::Gateway, 100, "Default gateway in the routing table".into());
    }

    for service in &host.services {
        let rule = SERVICES
            .iter()
            .find(|(source, pattern, ..)| *source == service.source && service.kind.contains(pattern));
        if let Some((_, _, kind, category, points)) = rule {
            add(*kind, *category, *points, format!("Announces {}", service.kind));
        }
    }

    let open = |port: u16| host.open_ports.iter().flatten().any(|open| open.port == port);
    for (ports, category, points) in PORTS {
        if ports.iter().all(|port| open(*port)) {
            let list: Vec<String> = ports.iter().map(ToString::to_string).collect();
            add(K::Ports, *category, *points, format!("Open port {}", list.join(" and ")));
        }
    }

    if let Some(hostname) = &host.hostname {
        let lower = hostname.to_lowercase();
        if let Some((pattern, category, points)) =
            HOSTNAMES.iter().find(|(pattern, ..)| has_word(&lower, pattern))
        {
            add(K::Hostname, *category, *points, format!("Host name contains \"{pattern}\""));
        }
    }
    if let Some(vendor) = &host.vendor {
        let lower = vendor.to_lowercase();
        if let Some((_, category, points)) = VENDORS.iter().find(|(pattern, ..)| has_word(&lower, pattern)) {
            add(K::Vendor, *category, *points, format!("Network card by {vendor}"));
        }
    }
    if host.mac.as_deref().is_some_and(is_randomized_mac) && !host.is_this_computer() {
        add(K::Mac, C::Smartphone, 20, "Randomized MAC address, as phones use".into());
    }
    found
}

/// Matches at the start of a word, so "hp" does not match "sharp".
fn has_word(text: &str, pattern: &str) -> bool {
    text.match_indices(pattern)
        .any(|(index, _)| text[..index].chars().next_back().is_none_or(|before| !before.is_alphanumeric()))
}

type ServiceRule = (ServiceSource, &'static str, EvidenceKind, DeviceCategory, u8);

const SERVICES: &[ServiceRule] = {
    use DeviceCategory as C;
    use EvidenceKind::{Explicit, Service};
    use ServiceSource::{Mdns, Ssdp};
    &[
        (Ssdp, "device:InternetGatewayDevice", Explicit, C::Router, 100),
        (Ssdp, "device:WLANAccessPointDevice", Explicit, C::AccessPoint, 100),
        (Ssdp, "device:Printer", Explicit, C::Printer, 100),
        (Ssdp, "device:MediaRenderer", Service, C::Iot, 40),
        (Ssdp, "dial-multiscreen-org", Service, C::Iot, 40),
        (Mdns, "_ipp._tcp", Explicit, C::Printer, 90),
        (Mdns, "_ipps._tcp", Explicit, C::Printer, 90),
        (Mdns, "_printer._tcp", Explicit, C::Printer, 90),
        (Mdns, "_pdl-datastream._tcp", Explicit, C::Printer, 90),
        (Mdns, "_hap._tcp", Explicit, C::Iot, 80),
        (Mdns, "_matter._tcp", Explicit, C::Iot, 80),
        (Mdns, "_googlecast._tcp", Service, C::Iot, 50),
        (Mdns, "_esphomelib._tcp", Explicit, C::Iot, 90),
        (Mdns, "_apple-mobdev2._tcp", Service, C::Smartphone, 50),
        (Mdns, "_axis-video._tcp", Explicit, C::Camera, 90),
        (Mdns, "_workstation._tcp", Service, C::Desktop, 30),
        (Mdns, "_nfs._tcp", Service, C::Server, 30),
    ]
};

const PORTS: &[(&[u16], DeviceCategory, u8)] = {
    use DeviceCategory as C;
    &[
        (&[9100], C::Printer, 40),
        (&[631, 515], C::Printer, 40),
        (&[554], C::Camera, 40),
        (&[62078], C::Smartphone, 50),
        (&[53, 80], C::Router, 40),
        (&[53, 443], C::Router, 40),
        (&[22, 3306], C::Server, 50),
        (&[22, 5432], C::Server, 50),
        (&[22, 6379], C::Server, 50),
        (&[22, 443], C::Server, 30),
        (&[32400], C::Server, 40),
        (&[3389], C::Desktop, 30),
        (&[139, 445], C::Desktop, 20),
        (&[1883], C::Iot, 20),
    ]
};

const HOSTNAMES: &[(&str, DeviceCategory, u8)] = {
    use DeviceCategory as C;
    &[
        ("iphone", C::Smartphone, 60),
        ("android", C::Smartphone, 50),
        ("galaxy", C::Smartphone, 50),
        ("redmi", C::Smartphone, 50),
        ("pixel", C::Smartphone, 50),
        ("oppo", C::Smartphone, 50),
        ("vivo", C::Smartphone, 50),
        ("realme", C::Smartphone, 50),
        ("macbook", C::Laptop, 60),
        ("laptop", C::Laptop, 50),
        ("thinkpad", C::Laptop, 50),
        ("desktop", C::Desktop, 30), // Windows also names laptops DESKTOP-XXXX
        ("printer", C::Printer, 50),
        ("camera", C::Camera, 40),
        ("ipcam", C::Camera, 50),
        ("server", C::Server, 40),
        ("nas", C::Server, 40),
        ("router", C::Router, 40),
        ("openwrt", C::Router, 50),
        ("switch", C::Switch, 40),
        ("ap", C::AccessPoint, 20),
    ]
};

const VENDORS: &[(&str, DeviceCategory, u8)] = {
    use DeviceCategory as C;
    &[
        ("brother", C::Printer, 30),
        ("seiko epson", C::Printer, 30),
        ("canon", C::Printer, 30),
        ("kyocera", C::Printer, 30),
        ("lexmark", C::Printer, 30),
        ("hikvision", C::Camera, 40),
        ("dahua", C::Camera, 40),
        ("axis communications", C::Camera, 40),
        ("reolink", C::Camera, 40),
        ("espressif", C::Iot, 40),
        ("tuya", C::Iot, 40),
        ("shelly", C::Iot, 40),
        ("sonos", C::Iot, 40),
        ("signify", C::Iot, 40),
        ("mikrotik", C::Router, 20),
        ("routerboard", C::Router, 20),
        ("tp-link", C::Router, 20),
        ("ruijie", C::Router, 20),
        ("tenda", C::Router, 20),
        ("netgear", C::Router, 20),
        ("d-link", C::Router, 20),
        ("zte", C::Router, 20),
        ("synology", C::Server, 40),
        ("qnap", C::Server, 40),
    ]
};

/// Operating system, only when something states it.
pub fn operating_system(host: &HostObservation) -> Option<(String, String)> {
    let banners = host.open_ports.iter().flatten().filter_map(|OpenPort { service, .. }| service.as_deref());
    let ssdp = host
        .services
        .iter()
        .filter(|service| service.source == ServiceSource::Ssdp)
        .filter_map(|service| service.name.as_deref());
    for (text, origin) in banners.map(|text| (text, "Service banner")).chain(ssdp.map(|text| (text, "UPnP")))
    {
        let known = [
            ("Ubuntu", "Ubuntu Linux"),
            ("Raspbian", "Raspberry Pi OS"),
            ("Debian", "Debian Linux"),
            ("OpenSSH_for_Windows", "Windows"),
            ("Microsoft-Windows", "Windows"),
            ("FreeBSD", "FreeBSD"),
            ("Linux", "Linux"),
        ];
        if let Some((_, name)) = known.iter().find(|(pattern, _)| text.contains(pattern)) {
            return Some(((*name).to_owned(), format!("{origin}: {text}")));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use super::*;
    use crate::device::DeviceService;

    fn host() -> HostObservation {
        HostObservation::new(Ipv4Addr::new(192, 168, 1, 5))
    }

    fn with_ports(mut host: HostObservation, ports: &[u16]) -> HostObservation {
        host.open_ports = Some(
            ports.iter().map(|port| OpenPort { port: *port, service: None, service_source: None }).collect(),
        );
        host
    }

    fn category(host: &HostObservation) -> DeviceCategory {
        classify(host, false).category
    }

    #[test]
    fn the_default_gateway_is_certain() {
        let result = classify(&host(), true);
        assert_eq!((result.category, result.score), (DeviceCategory::Gateway, 100));
    }

    #[test]
    fn a_vendor_name_alone_is_never_enough() {
        for (vendor, ..) in VENDORS {
            let host = HostObservation { vendor: Some(vendor.to_string()), ..host() };
            let result = classify(&host, false);
            assert_eq!(result.category, DeviceCategory::Unknown, "{vendor}");
            assert_eq!(result.evidence.len(), 1, "{vendor}");
        }
    }

    #[test]
    fn independent_hints_add_up() {
        let printer = HostObservation { vendor: Some("Brother Industries, Ltd.".into()), ..host() };
        assert_eq!(category(&printer), DeviceCategory::Unknown);
        assert_eq!(category(&with_ports(printer, &[9100])), DeviceCategory::Printer);
        // Several hints of one kind do not count as independent.
        assert_eq!(category(&with_ports(host(), &[9100, 515, 631])), DeviceCategory::Unknown);
    }

    #[test]
    fn a_device_that_states_its_role_is_believed() {
        let service = |source, kind: &str| DeviceService { source, kind: kind.into(), name: None };
        let mut router = host();
        router
            .services
            .insert(service(ServiceSource::Ssdp, "urn:schemas-upnp-org:device:InternetGatewayDevice:1"));
        assert_eq!(category(&router), DeviceCategory::Router);
        let mut printer = host();
        printer.services.insert(service(ServiceSource::Mdns, "_ipp._tcp"));
        assert_eq!(category(&printer), DeviceCategory::Printer);
    }

    #[test]
    fn a_phone_needs_more_than_a_randomized_address() {
        let phone = HostObservation { mac: Some("da:00:00:00:00:01".into()), ..host() };
        assert_eq!(category(&phone), DeviceCategory::Unknown);
        assert_eq!(
            category(&HostObservation { hostname: Some("Galaxy-A54".into()), ..phone }),
            DeviceCategory::Smartphone
        );
    }

    #[test]
    fn contradicting_hints_stay_unknown() {
        let mut odd = host();
        for kind in ["_ipp._tcp", "_axis-video._tcp"] {
            odd.services.insert(DeviceService { source: ServiceSource::Mdns, kind: kind.into(), name: None });
        }
        assert_eq!(category(&odd), DeviceCategory::Unknown);
    }

    #[test]
    fn words_match_only_at_their_start() {
        assert!(has_word("sharp-nas", "nas"));
        assert!(!has_word("bananas", "nas"));
    }

    #[test]
    fn reads_the_operating_system_only_from_statements() {
        assert_eq!(operating_system(&with_ports(host(), &[22])), None);
        let mut server = host();
        server.open_ports = Some(vec![OpenPort {
            port: 22,
            service: Some("SSH-2.0-OpenSSH_9.6p1 Ubuntu-3ubuntu13".into()),
            service_source: None,
        }]);
        assert_eq!(operating_system(&server).map(|(name, _)| name).as_deref(), Some("Ubuntu Linux"));
    }
}
