//! Collects evidence about connections and turns it into a map.

use std::{
    net::{IpAddr, Ipv4Addr},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use futures_util::{StreamExt, future::join_all, stream};
use ipnet::Ipv4Net;
use netscope_domain::{
    device::{Device, DeviceCategory, KnownNetwork},
    network::{InterfaceKind, NetworkInterface},
    topology::{
        ConnectionType, EvidenceMethod, Fact, Observation, Observer, Position, TopologyInput, TopologyMap,
        build,
    },
};
use serde::{Deserialize, Serialize};
use specta::Type;
use tokio::{sync::Mutex, time::sleep};

use crate::{
    AppError, AppResult, ErrorCode,
    diagnostics::scope_of,
    ports::{
        CredentialStore, DeviceRepository, HostProbe, Neighbor, NeighborState, PathProbe, ProbeSession,
        Reading, ScanScope, SnmpCredential, SnmpProfile, SnmpReader, TopologyRepository,
    },
    scanning::mac_of,
};

/// Only used to find the way out. Tracing stops at the first public router, so it is hardly ever reached.
pub const TRACE_TARGET: Ipv4Addr = Ipv4Addr::new(1, 1, 1, 1);
const MOST_HOPS: u8 = 8;
const MOST_SILENT_HOPS: usize = 4;
const HOP_TIMEOUT: Duration = Duration::from_millis(1000);
/// Devices in other networks are only looked for this far away.
const MOST_STEPS: u8 = 5;
const MOST_REMOTE_DEVICES: usize = 256;
const REMOTE_AT_ONCE: usize = 16;
const HOP_TRIES: usize = 2;
const PING_TIMEOUT: Duration = Duration::from_millis(1000);
/// Linux waits 5 seconds before it checks an old entry again.
const ARP_CHECKS: usize = 40;
const ARP_INTERVAL: Duration = Duration::from_millis(200);
const LONGEST_NAME: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SourceOutcome {
    Found,
    Nothing,
    Unavailable,
}

/// What happened with one source of evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SourceReport {
    pub name: String,
    pub outcome: SourceOutcome,
    pub message: String,
    pub remediation: Option<String>,
}

impl SourceReport {
    fn new(name: impl Into<String>, outcome: SourceOutcome, message: impl Into<String>) -> Self {
        Self { name: name.into(), outcome, message: message.into(), remediation: None }
    }

    fn unavailable(name: impl Into<String>, message: String, remediation: Option<String>) -> Self {
        Self { remediation, ..Self::new(name, SourceOutcome::Unavailable, message) }
    }
}

pub struct TopologyService<H, P, S, C, R, D> {
    hosts: H,
    path: P,
    snmp: S,
    credentials: C,
    repository: R,
    devices: D,
    collecting: Mutex<()>,
}

fn rejected(message: &str) -> AppError {
    AppError::new(ErrorCode::TopologyRejected, message)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
}

fn gateway_of(network: &KnownNetwork) -> Option<Ipv4Addr> {
    network.gateway_ip.as_ref()?.parse().ok()
}

/// The MAC address that answers now. An address the OS only remembers counts when a ping, which is
/// sent to that MAC address, is answered.
async fn fresh_mac(session: &impl ProbeSession, ip: Ipv4Addr) -> Option<String> {
    if let Some(mac) = session.solicit(ip).await {
        return Some(mac);
    }
    let has_answered = session.ping(ip, PING_TIMEOUT).await.is_some();
    for _ in 0..ARP_CHECKS {
        let entry = session.neighbors().await.into_iter().find(|entry| entry.ip == ip);
        if let Some(Neighbor { mac: Some(mac), state, .. }) = entry
            && (state == NeighborState::Confirmed || (state == NeighborState::Remembered && has_answered))
        {
            return Some(mac);
        }
        sleep(ARP_INTERVAL).await;
    }
    None
}

fn counted(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

fn is_public(ip: Ipv4Addr) -> bool {
    let is_provider_nat = ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64;
    !(ip.is_private() || ip.is_link_local() || ip.is_loopback() || is_provider_nat)
}

impl<H, P, S, C, R, D> TopologyService<H, P, S, C, R, D>
where
    H: HostProbe,
    P: PathProbe,
    S: SnmpReader,
    C: CredentialStore,
    R: TopologyRepository,
    D: DeviceRepository,
{
    pub fn new(hosts: H, path: P, snmp: S, credentials: C, repository: R, devices: D) -> Self {
        Self { hosts, path, snmp, credentials, repository, devices, collecting: Mutex::new(()) }
    }

    async fn network(&self, id: i64) -> AppResult<KnownNetwork> {
        self.devices
            .networks()
            .await?
            .into_iter()
            .find(|network| network.id == id)
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "This network is no longer in the database"))
    }

    pub async fn map(&self, network_id: i64, stale_after_hours: u32) -> AppResult<TopologyMap> {
        let network = self.network(network_id).await?;
        let mut map = build(TopologyInput {
            network: network.cidr.parse().ok(),
            gateway: network.gateway_ip.and_then(|ip| ip.parse().ok()),
            gateway_seen_at: network.last_scan_at.unwrap_or_default(),
            devices: self.devices.devices(network_id).await?,
            observations: self.repository.observations(network_id).await?,
            now: now_ms(),
            stale_after_ms: i64::from(stale_after_hours) * 3_600_000,
        });
        self.repository.sync(network_id, &mut map).await?;
        Ok(map)
    }

    /// Asks every source that is available. `trace` sends a few packets towards the Internet.
    pub async fn collect(
        &self,
        network_id: i64,
        interface: &NetworkInterface,
        trace: bool,
    ) -> AppResult<Vec<SourceReport>> {
        let _only_one =
            self.collecting.try_lock().map_err(|_| rejected("The map is already being updated"))?;
        let network = self.network(network_id).await?;
        let source = address_in(interface, &network).ok_or_else(|| {
            rejected("This computer is not connected to that network now")
                .with_remediation("Choose the current network, or connect to the other one.")
        })?;
        let scope = ScanScope { interface: interface.clone(), source, is_on_link: true };
        let (session, _) = self.hosts.open(&scope).await;
        // Many networks use the same addresses, so the gateway must also be the same device. What the
        // OS remembers is enough here, because it forgets its neighbors when the connection changes.
        if let (Some(known), Some(gateway)) = (&network.gateway_mac, gateway_of(&network)) {
            match mac_of(&session, gateway).await {
                Some(mac) if mac == *known => {}
                Some(_) => {
                    return Err(rejected(
                        "This computer is on a different network that uses the same addresses",
                    )
                    .with_remediation("Scan this network, and choose it on the map."));
                }
                None => {
                    return Err(rejected(
                        "The router does not answer, so this network could not be recognized",
                    )
                    .with_remediation("Try again in a minute."));
                }
            }
        }
        let devices = self.devices.devices(network_id).await?;
        let (path, remote, wifi, lldp, snmp) = tokio::join!(
            async {
                match trace {
                    true => Some(self.trace(network_id, source, &devices).await),
                    false => None,
                }
            },
            self.place_remote(network_id, source, &network, &devices),
            self.read_wifi(network_id, interface),
            self.read_lldp(network_id, interface),
            self.read_snmp(network_id, &devices, &session),
        );
        let mut reports = vec![];
        reports.extend(path.transpose()?);
        reports.extend(remote?);
        reports.extend(wifi?);
        reports.push(lldp?);
        reports.extend(snmp?);
        Ok(reports)
    }

    /// Finds the router in front of each known device that is in another network.
    async fn place_remote(
        &self,
        network_id: i64,
        source: Ipv4Addr,
        network: &KnownNetwork,
        devices: &[Device],
    ) -> AppResult<Option<SourceReport>> {
        let Ok(local) = network.cidr.parse::<Ipv4Net>() else { return Ok(None) };
        let remote: Vec<(i64, Ipv4Addr)> = devices
            .iter()
            .filter_map(|device| Some((device.id, *device.ips.first()?)))
            .filter(|(_, ip)| !local.contains(ip))
            .take(MOST_REMOTE_DEVICES)
            .collect();
        if remote.is_empty() {
            return Ok(None);
        }
        let gateway = gateway_of(network);
        let facts: Vec<Fact> = stream::iter(remote.iter().copied())
            .map(|(device_id, ip)| async move {
                let (router, is_router) = self.router_before(source, ip, gateway).await?;
                Some(Fact::Behind { device_id, router, is_router })
            })
            .buffer_unordered(REMOTE_AT_ONCE)
            .filter_map(|fact| async { fact })
            .collect()
            .await;
        const NAME: &str = "Other networks";
        if facts.is_empty() {
            return Ok(Some(SourceReport::new(NAME, SourceOutcome::Nothing, "No device there answered")));
        }
        self.repository.replace_facts(network_id, "behind", &facts).await?;
        let message = format!("{} of {} placed", facts.len(), counted(remote.len(), "device"));
        Ok(Some(SourceReport::new(NAME, SourceOutcome::Found, message)))
    }

    /// The router in front of a device, and whether the device is that router.
    async fn router_before(
        &self,
        source: Ipv4Addr,
        ip: Ipv4Addr,
        gateway: Option<Ipv4Addr>,
    ) -> Option<(Ipv4Addr, bool)> {
        for ttl in 1..=MOST_STEPS {
            if self.path.reaches(source, ip, ttl, HOP_TIMEOUT).await.is_none() {
                continue;
            }
            let router = match ttl {
                // The first router is known from the routing table, even when it stays silent.
                1 | 2 if gateway.is_some() => gateway,
                1 => None,
                _ => self.path.hop(source, ip, ttl - 1, HOP_TIMEOUT).await.map(|reply| reply.from),
            };
            return router.map(|router| (router, ttl == 1));
        }
        None
    }

    /// The own routers on the way to the Internet, nearest first. Looks anew, because another network may
    /// use the same addresses, and stores nothing.
    pub async fn find_routers(&self, interface: &NetworkInterface, network_id: Option<i64>) -> Vec<Ipv4Addr> {
        let gateways = interface.gateways.iter().filter_map(|gateway| match gateway {
            IpAddr::V4(gateway) => Some(*gateway),
            IpAddr::V6(_) => None,
        });
        let mut routers: Vec<Ipv4Addr> = gateways.collect();
        let (Some(scope), Some(gateway)) = (scope_of(interface), routers.first().copied()) else {
            return routers;
        };
        let mut facts = vec![Fact::Trace { hops: self.hops(scope.source).await }];
        facts.extend(self.dialing_router(scope.source).await);
        let devices = match network_id {
            Some(id) => self.devices.devices(id).await.unwrap_or_default(),
            None => vec![],
        };
        let now = now_ms();
        let map = build(TopologyInput {
            network: None,
            gateway: Some(gateway),
            gateway_seen_at: now,
            devices,
            observations: facts.into_iter().map(|fact| Observation { fact, observed_at: now }).collect(),
            now,
            stale_after_ms: i64::MAX,
        });
        for router in map.routers {
            if !routers.contains(&router) {
                routers.push(router);
            }
        }
        routers
    }

    async fn hops(&self, source: Ipv4Addr) -> Vec<Option<Ipv4Addr>> {
        let mut hops: Vec<Option<Ipv4Addr>> = vec![];
        for ttl in 1..=MOST_HOPS {
            let mut reply = None;
            for _ in 0..HOP_TRIES {
                reply = self.path.hop(source, TRACE_TARGET, ttl, HOP_TIMEOUT).await;
                if reply.is_some() {
                    break;
                }
            }
            hops.push(reply.map(|reply| reply.from));
            let is_outside = reply.is_some_and(|reply| reply.reached_target || is_public(reply.from));
            let gave_up = hops.iter().rev().take_while(|hop| hop.is_none()).count() >= MOST_SILENT_HOPS;
            if is_outside || gave_up {
                break;
            }
        }
        hops
    }

    async fn dialing_router(&self, source: Ipv4Addr) -> Option<Fact> {
        for _ in 0..HOP_TRIES {
            if let Some(router) = self.path.pppoe_router(source, TRACE_TARGET, HOP_TIMEOUT).await {
                return Some(Fact::DialsProvider { router });
            }
        }
        None
    }

    async fn trace(&self, network_id: i64, source: Ipv4Addr, devices: &[Device]) -> AppResult<SourceReport> {
        const NAME: &str = "Path to the Internet";
        let hops = self.hops(source).await;
        let answered = hops.iter().flatten().count();
        if answered == 0 {
            // Keeps what an earlier trace found; silence proves nothing.
            return Ok(SourceReport::new(NAME, SourceOutcome::Nothing, "No router answered"));
        }
        for device in devices.iter().filter(|device| device.category == DeviceCategory::Unknown) {
            if device.ips.iter().any(|ip| hops.contains(&Some(*ip))) {
                let reason = "Passed on a packet on the way to the Internet";
                self.repository.identify(device.id, DeviceCategory::Router, reason).await?;
            }
        }
        let mut facts = vec![Fact::Trace { hops }];
        facts.extend(self.dialing_router(source).await);
        self.repository.replace_facts(network_id, "trace", &facts).await?;
        Ok(SourceReport::new(NAME, SourceOutcome::Found, format!("{} answered", counted(answered, "router"))))
    }

    async fn read_wifi(
        &self,
        network_id: i64,
        interface: &NetworkInterface,
    ) -> AppResult<Option<SourceReport>> {
        let wifi = interface.wifi.as_ref();
        let facts: Vec<Fact> = wifi
            .and_then(|wifi| Some(Fact::Wifi { bssid: wifi.bssid.clone()?, ssid: wifi.ssid.clone() }))
            .into_iter()
            .collect();
        // On cable, an earlier WiFi connection is no longer true.
        if interface.kind != InterfaceKind::Wifi || !facts.is_empty() {
            self.repository.replace_facts(network_id, "wifi", &facts).await?;
        }
        Ok((interface.kind == InterfaceKind::Wifi).then(|| {
            if facts.is_empty() {
                let message = "The access point in use could not be read";
                SourceReport::unavailable("WiFi", message.into(), None)
            } else {
                SourceReport::new("WiFi", SourceOutcome::Found, "Access point identified")
            }
        }))
    }

    async fn read_lldp(&self, network_id: i64, interface: &NetworkInterface) -> AppResult<SourceReport> {
        const NAME: &str = "LLDP";
        let neighbors = match self.path.lldp(interface).await {
            Reading::Found(neighbors) => neighbors,
            Reading::Unavailable { message, remediation } => {
                return Ok(SourceReport::unavailable(NAME, message, remediation));
            }
        };
        let count = neighbors.len();
        let facts: Vec<_> = neighbors
            .into_iter()
            .map(|remote| Fact::Neighbor {
                observer: Observer::ThisComputer,
                method: EvidenceMethod::Lldp,
                local_port: Some(interface.name.clone()),
                remote,
            })
            .collect();
        self.repository.replace_facts(network_id, "lldp", &facts).await?;
        Ok(if count == 0 {
            SourceReport::new(NAME, SourceOutcome::Nothing, "No neighbor announced itself on this cable")
        } else {
            SourceReport::new(NAME, SourceOutcome::Found, counted(count, "neighbor"))
        })
    }

    async fn read_snmp(
        &self,
        network_id: i64,
        devices: &[Device],
        session: &H::Session,
    ) -> AppResult<Vec<SourceReport>> {
        let targets = self.repository.snmp_targets(network_id).await?;
        let reads = targets.iter().filter_map(|(id, reference)| {
            let device = devices.iter().find(|device| device.id == *id)?;
            Some(self.read_device(network_id, device, reference, session))
        });
        join_all(reads).await.into_iter().collect()
    }

    async fn read_device(
        &self,
        network_id: i64,
        device: &Device,
        reference: &str,
        session: &H::Session,
    ) -> AppResult<SourceReport> {
        let Some(ip) = device.ips.first().copied() else {
            return Ok(SourceReport::unavailable("SNMP", "The device has no address".into(), None));
        };
        let label = device.custom_name.as_ref().or(device.hostname.as_ref());
        let name = format!("SNMP {}", label.cloned().unwrap_or_else(|| ip.to_string()));
        let secret = match self.credentials.load(reference).await {
            Ok(secret) => secret,
            // The other sources still work when the password storage is locked.
            Err(error) => return Ok(SourceReport::unavailable(name, error.message, error.remediation)),
        };
        let Some(credential) = secret.and_then(|text| serde_json::from_str::<SnmpCredential>(&text).ok())
        else {
            let remedy = "Delete the SNMP profile and enter it again.".to_owned();
            return Ok(SourceReport::unavailable(name, "The saved password is gone".into(), Some(remedy)));
        };
        // An address can move to another device, which must not receive the password. Checked last,
        // because unlocking the password storage can take a while.
        let refusal = match fresh_mac(session, ip).await {
            Some(mac) if device.macs.contains(&mac) => None,
            Some(_) => {
                Some(("Not asked, because another device uses this address now", "Scan the network again."))
            }
            None => Some((
                "Not asked, because the device does not answer",
                "Check that it is on, and try again in a minute.",
            )),
        };
        if let Some((message, remedy)) = refusal {
            return Ok(SourceReport::unavailable(name, message.into(), Some(remedy.into())));
        }
        self.repository.audit("snmp_read", &ip.to_string()).await?;
        let report = match self.snmp.read(ip, &credential).await {
            Reading::Found(report) => report,
            Reading::Unavailable { message, remediation } => {
                return Ok(SourceReport::unavailable(name, message, remediation));
            }
        };
        let message = format!(
            "{}, {} with devices",
            counted(report.neighbors.len(), "neighbor"),
            counted(report.ports.iter().filter(|(_, macs)| !macs.is_empty()).count(), "port")
        );
        let has_links = !report.neighbors.is_empty() || !report.ports.is_empty();
        let mut facts = vec![Fact::Identity {
            device_id: device.id,
            name: report.name,
            macs: report.macs,
            ips: report.ips,
        }];
        facts.extend(report.neighbors.into_iter().map(|(local_port, remote, is_cdp)| Fact::Neighbor {
            observer: Observer::Device(device.id),
            method: if is_cdp { EvidenceMethod::SnmpCdp } else { EvidenceMethod::SnmpLldp },
            local_port,
            remote,
        }));
        facts.extend(report.ports.into_iter().map(|(port, macs)| Fact::PortMacs {
            device_id: device.id,
            port,
            macs,
        }));
        self.repository.replace_facts(network_id, &format!("snmp:{}", device.id), &facts).await?;
        if let Some((category, reason)) = report.role {
            self.repository.identify(device.id, category, &reason).await?;
        }
        let outcome = if has_links { SourceOutcome::Found } else { SourceOutcome::Nothing };
        Ok(SourceReport::new(name, outcome, message))
    }

    pub async fn place(
        &self,
        network_id: i64,
        node: Option<&str>,
        position: Option<Position>,
    ) -> AppResult<()> {
        if position.is_some_and(|position| !position.x.is_finite() || !position.y.is_finite()) {
            return Err(rejected("This position is not valid"));
        }
        self.repository.place(network_id, node, position).await
    }

    /// Adds or removes a link drawn by the user.
    pub async fn set_link(
        &self,
        network_id: i64,
        a: i64,
        b: i64,
        connection: Option<ConnectionType>,
    ) -> AppResult<()> {
        if a == b {
            return Err(rejected("Choose two different devices"));
        }
        if connection.is_some_and(|connection| !connection.is_physical()) {
            return Err(rejected("Only cable and WiFi links can be added by hand"));
        }
        let devices = self.devices.devices(network_id).await?;
        if [a, b].iter().any(|id| !devices.iter().any(|device| device.id == *id)) {
            return Err(AppError::new(ErrorCode::NotFound, "This device is not part of this network"));
        }
        self.repository.set_link(network_id, a.min(b), a.max(b), connection).await
    }

    pub async fn snmp_profiles(&self) -> AppResult<Vec<SnmpProfile>> {
        self.repository.snmp_profiles().await
    }

    /// Returns `false` when the password is only remembered until NetScope closes.
    pub async fn add_snmp_profile(&self, name: &str, credential: &SnmpCredential) -> AppResult<bool> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > LONGEST_NAME {
            return Err(rejected("Enter a name of at most 60 characters"));
        }
        check(credential)?;
        if self.repository.snmp_profiles().await?.iter().any(|profile| profile.name == name) {
            return Err(rejected("There is already a profile with this name"));
        }
        let reference = format!("snmp-{}-{:08x}", now_ms(), std::process::id());
        let secret = serde_json::to_string(credential)
            .map_err(|_| AppError::new(ErrorCode::Internal, "The profile could not be prepared"))?;
        let is_kept = self.credentials.save(&reference, &secret).await?;
        if let Err(error) = self.repository.add_snmp_profile(name, credential.version(), &reference).await {
            self.credentials.delete(&reference).await.ok();
            return Err(error);
        }
        self.repository.audit("snmp_profile_added", name).await?;
        Ok(is_kept)
    }

    pub async fn delete_snmp_profile(&self, id: i64) -> AppResult<()> {
        let reference = self.repository.delete_snmp_profile(id).await?;
        self.repository.audit("snmp_profile_deleted", &reference).await?;
        self.credentials.delete(&reference).await
    }

    pub async fn assign_snmp_profile(&self, device_id: i64, profile_id: Option<i64>) -> AppResult<()> {
        self.repository.assign_snmp_profile(device_id, profile_id).await
    }
}

fn check(credential: &SnmpCredential) -> AppResult<()> {
    match credential {
        SnmpCredential::V1 { community } | SnmpCredential::V2c { community } if community.is_empty() => {
            Err(rejected("Enter the community"))
        }
        SnmpCredential::V3 { username, .. } if username.is_empty() => Err(rejected("Enter the user name")),
        SnmpCredential::V3 { auth: None, cipher: Some(_), .. } => {
            Err(rejected("Encryption needs authentication as well"))
        }
        SnmpCredential::V3 { auth: Some(_), auth_password, .. } if auth_password.len() < 8 => {
            Err(rejected("The authentication password needs at least 8 characters"))
        }
        SnmpCredential::V3 { cipher: Some(_), cipher_password, .. } if cipher_password.len() < 8 => {
            Err(rejected("The encryption password needs at least 8 characters"))
        }
        _ => Ok(()),
    }
}

/// This computer's address in the network, if the interface is connected to it now.
fn address_in(interface: &NetworkInterface, network: &KnownNetwork) -> Option<Ipv4Addr> {
    let range: Ipv4Net = network.cidr.parse().ok()?;
    let gateway: Option<IpAddr> = network.gateway_ip.as_ref().and_then(|ip| ip.parse().ok());
    if gateway.is_some_and(|gateway| !interface.gateways.contains(&gateway)) {
        return None;
    }
    interface.ipv4.iter().find_map(|address| match address.address {
        IpAddr::V4(ip) if range.contains(&ip) => Some(ip),
        _ => None,
    })
}

#[cfg(test)]
mod tests;
