//! How devices are connected, and how sure that is. Every link carries the evidence it rests on.
//! Neighbouring IP addresses, equal vendors or low latency never create a link.

mod build;
mod names;
#[cfg(test)]
mod tests;

use std::net::Ipv4Addr;

use ipnet::Ipv4Net;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::device::{Device, DeviceCategory};

pub use build::build;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Unknown,
    /// One indirect hint.
    Weak,
    /// Observed directly, or supported by independent hints.
    Strong,
    /// A device stated this link itself (LLDP or CDP).
    Confirmed,
}

impl Confidence {
    fn lowered(self) -> Self {
        match self {
            Self::Confirmed => Self::Strong,
            Self::Strong => Self::Weak,
            Self::Weak | Self::Unknown => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionType {
    Ethernet,
    Wireless,
    /// A physical link of unknown type.
    Unknown,
    /// Same local network; the path in between is not known.
    L2Membership,
    L3Gateway,
    L3Hop,
}

impl ConnectionType {
    pub fn is_physical(self) -> bool {
        matches!(self, Self::Ethernet | Self::Wireless | Self::Unknown)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceMethod {
    Arp,
    Route,
    Traceroute,
    Lldp,
    SnmpLldp,
    SnmpCdp,
    SnmpFdb,
    WifiAssoc,
    User,
}

/// A device as its neighbor describes it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteDevice {
    pub mac: Option<String>,
    pub ip: Option<Ipv4Addr>,
    pub name: Option<String>,
    pub port: Option<String>,
    pub category: DeviceCategory,
}

/// Role from the capability bits of LLDP (IEEE 802.1AB, table 8-4), bit 0 being "other".
pub fn role_from_capabilities(bits: u16) -> DeviceCategory {
    const BRIDGE: u16 = 1 << 2;
    const ACCESS_POINT: u16 = 1 << 3;
    const ROUTER: u16 = 1 << 4;
    match bits {
        _ if bits & ACCESS_POINT != 0 => DeviceCategory::AccessPoint,
        _ if bits & ROUTER != 0 => DeviceCategory::Router,
        _ if bits & BRIDGE != 0 => DeviceCategory::Switch,
        _ => DeviceCategory::Unknown,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Observer {
    ThisComputer,
    Device(i64),
}

/// What one source reported. Facts are stored; links are derived from them again each time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum Fact {
    /// Routers on the way to the Internet, up to the first public one. `None` did not answer.
    Trace {
        hops: Vec<Option<Ipv4Addr>>,
    },
    /// The router that dials in to the provider: its next link is as narrow as PPPoE makes it.
    DialsProvider {
        router: Ipv4Addr,
    },
    /// A device in another network, which answers a ping exactly one step after this router.
    Behind {
        device_id: i64,
        router: Ipv4Addr,
        /// It answers at the router itself, so it is another address of that router.
        is_router: bool,
    },
    Wifi {
        bssid: String,
        ssid: Option<String>,
    },
    Neighbor {
        observer: Observer,
        method: EvidenceMethod,
        local_port: Option<String>,
        remote: RemoteDevice,
    },
    /// Further addresses of a device, from SNMP.
    Identity {
        device_id: i64,
        name: Option<String>,
        macs: Vec<String>,
        ips: Vec<Ipv4Addr>,
    },
    /// Addresses a switch learned on one port.
    PortMacs {
        device_id: i64,
        port: String,
        macs: Vec<String>,
    },
    /// Drawn by the user.
    Link {
        a: i64,
        b: i64,
        connection: ConnectionType,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
    pub fact: Fact,
    pub observed_at: i64,
}

pub struct TopologyInput {
    pub network: Option<Ipv4Net>,
    pub gateway: Option<Ipv4Addr>,
    /// When the gateway was last read from the routing table.
    pub gateway_seen_at: i64,
    pub devices: Vec<Device>,
    pub observations: Vec<Observation>,
    pub now: i64,
    /// Links not verified for this long lose one level of confidence.
    pub stale_after_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    Device,
    /// Something is there, but it was not found by a scan.
    UnknownDevice,
    /// The local network, where the physical path is not known.
    Segment,
    Internet,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TopologyNode {
    /// Stays the same between updates.
    pub id: String,
    pub kind: NodeKind,
    pub label: String,
    pub device: Option<Device>,
    pub category: DeviceCategory,
    /// Where the user dragged it.
    pub position: Option<Position>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
pub struct Position {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LinkEvidence {
    pub method: EvidenceMethod,
    pub text: String,
    pub observed_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TopologyEdge {
    pub id: String,
    pub source: String,
    pub target: String,
    pub connection: ConnectionType,
    pub is_physical: bool,
    pub confidence: Confidence,
    pub is_manual: bool,
    /// Not verified for a while, so the confidence was lowered.
    pub is_stale: bool,
    /// Other evidence disagrees, so the confidence was lowered.
    pub has_conflict: bool,
    pub source_port: Option<String>,
    pub target_port: Option<String>,
    pub evidence: Vec<LinkEvidence>,
    pub first_seen_at: i64,
    pub last_verified_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TopologyMap {
    pub nodes: Vec<TopologyNode>,
    pub edges: Vec<TopologyEdge>,
    /// Plain-language remarks about the map as a whole.
    pub notes: Vec<String>,
    /// Own routers on the way to the Internet, nearest first.
    #[serde(skip)]
    pub routers: Vec<Ipv4Addr>,
}
