//! Turns MIB tables into facts about ports and neighbors.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    net::Ipv4Addr,
};

use netscope_application::ports::SnmpReport;
use netscope_domain::{
    device::DeviceCategory,
    topology::{RemoteDevice, role_from_capabilities},
};

use super::session::{Data, Failure, Row, Session};
use crate::inspect::clean;

const SYS_DESCR: &[u64] = &[1, 3, 6, 1, 2, 1, 1, 1, 0];
const SYS_NAME: &[u64] = &[1, 3, 6, 1, 2, 1, 1, 5, 0];
const SYS_SERVICES: &[u64] = &[1, 3, 6, 1, 2, 1, 1, 7, 0];
const IP_FORWARDING: &[u64] = &[1, 3, 6, 1, 2, 1, 4, 1, 0];
const BRIDGE_PORTS: &[u64] = &[1, 3, 6, 1, 2, 1, 17, 1, 2, 0];
const BRIDGE_ADDRESS: &[u64] = &[1, 3, 6, 1, 2, 1, 17, 1, 1, 0];
const IF_DESCR: &[u64] = &[1, 3, 6, 1, 2, 1, 2, 2, 1, 2];
const IF_ADDRESS: &[u64] = &[1, 3, 6, 1, 2, 1, 2, 2, 1, 6];
const IF_NAME: &[u64] = &[1, 3, 6, 1, 2, 1, 31, 1, 1, 1, 1];
const IP_ADDRESSES: &[u64] = &[1, 3, 6, 1, 2, 1, 4, 20, 1, 1];
const BRIDGE_PORT_INTERFACE: &[u64] = &[1, 3, 6, 1, 2, 1, 17, 1, 4, 1, 2];
const FDB_PORT: &[u64] = &[1, 3, 6, 1, 2, 1, 17, 4, 3, 1, 2];
const FDB_STATUS: &[u64] = &[1, 3, 6, 1, 2, 1, 17, 4, 3, 1, 3];
const VLAN_FDB_PORT: &[u64] = &[1, 3, 6, 1, 2, 1, 17, 7, 1, 2, 2, 1, 2];
const VLAN_FDB_STATUS: &[u64] = &[1, 3, 6, 1, 2, 1, 17, 7, 1, 2, 2, 1, 3];
const LLDP_LOCAL_PORT: &[u64] = &[1, 0, 8802, 1, 1, 2, 1, 3, 7, 1, 3];
const LLDP_LOCAL_PORT_DESCR: &[u64] = &[1, 0, 8802, 1, 1, 2, 1, 3, 7, 1, 4];
const LLDP_REMOTE: [u64; 10] = [1, 0, 8802, 1, 1, 2, 1, 4, 1, 1];
const LLDP_REMOTE_ADDRESS: &[u64] = &[1, 0, 8802, 1, 1, 2, 1, 4, 2, 1, 3];
const CDP_CACHE: [u64; 13] = [1, 3, 6, 1, 4, 1, 9, 9, 23, 1, 2, 1, 1];

const LEARNED: i64 = 3;
const SUBTYPE_MAC_CHASSIS: i64 = 4;
const SUBTYPE_MAC_PORT: i64 = 3;
const IPV4: u64 = 1;
const LAYER_2: i64 = 0x02;
const LAYER_3: i64 = 0x04;
/// Linux computers also have small bridges, for example for containers.
const FEWEST_SWITCH_PORTS: i64 = 4;

pub async fn read(session: &mut Session) -> Result<SnmpReport, Failure> {
    // Every device that speaks SNMP has a description, so this also tests the password.
    let description = session.get(SYS_DESCR).await?.and_then(text);
    let name = session.get(SYS_NAME).await?.and_then(text);
    let services = session.get(SYS_SERVICES).await?.and_then(number);
    let forwards = session.get(IP_FORWARDING).await?.and_then(number) == Some(1);
    let bridge_ports = session.get(BRIDGE_PORTS).await?.and_then(number);

    let names = Ports::read(session).await?;
    let mut macs: BTreeSet<String> = names.macs.values().cloned().collect();
    macs.extend(session.get(BRIDGE_ADDRESS).await?.and_then(mac));
    let ips = session.walk(IP_ADDRESSES).await?.into_iter().filter_map(|(_, value)| address(&value));
    let ips: Vec<_> = ips.filter(|ip| !ip.is_loopback()).collect();

    let mut neighbors = lldp(session, &names).await?;
    neighbors.extend(cdp(session, &names).await?);
    Ok(SnmpReport {
        role: role(services, forwards, bridge_ports),
        ports: forwarding_table(session, &names).await?,
        name,
        description,
        macs: macs.into_iter().collect(),
        ips,
        neighbors,
    })
}

fn role(services: Option<i64>, forwards: bool, ports: Option<i64>) -> Option<(DeviceCategory, String)> {
    let has = |layer: i64| services.is_some_and(|services| services & layer != 0);
    match ports {
        Some(ports) if ports >= FEWEST_SWITCH_PORTS && has(LAYER_2) => {
            Some((DeviceCategory::Switch, format!("Says over SNMP that it is a switch with {ports} ports")))
        }
        _ if forwards && has(LAYER_3) => {
            Some((DeviceCategory::Router, "Says over SNMP that it is a router".into()))
        }
        _ => None,
    }
}

fn number(data: Data) -> Option<i64> {
    if let Data::Number(number) = data { Some(number) } else { None }
}

fn text(data: Data) -> Option<String> {
    if let Data::Bytes(bytes) = data { clean(&String::from_utf8_lossy(&bytes)) } else { None }
}

fn format_mac(bytes: &[u8]) -> Option<String> {
    (bytes.len() == 6 && bytes.iter().any(|byte| *byte != 0))
        .then(|| bytes.iter().map(|byte| format!("{byte:02x}")).collect::<Vec<_>>().join(":"))
}

fn mac(data: Data) -> Option<String> {
    if let Data::Bytes(bytes) = data { format_mac(&bytes) } else { None }
}

fn address(data: &Data) -> Option<Ipv4Addr> {
    match data {
        Data::Address(ip) => Some(Ipv4Addr::from(*ip)),
        Data::Bytes(bytes) => <[u8; 4]>::try_from(bytes.as_slice()).ok().map(Ipv4Addr::from),
        Data::Number(_) => None,
    }
}

fn mac_from_index(index: &[u64]) -> Option<String> {
    let bytes: Option<Vec<u8>> = index.iter().map(|part| u8::try_from(*part).ok()).collect();
    format_mac(&bytes?)
}

/// Different tables number ports differently. Everything is translated to the interface name.
#[derive(Default)]
struct Ports {
    names: HashMap<u64, String>,
    descriptions: HashMap<String, u64>,
    macs: HashMap<u64, String>,
    bridge: HashMap<u64, u64>,
}

impl Ports {
    async fn read(session: &mut Session) -> Result<Self, Failure> {
        let by_index =
            |rows: Vec<Row>| rows.into_iter().filter_map(|(index, value)| Some((*index.first()?, value)));
        let descriptions: HashMap<u64, String> = by_index(session.walk(IF_DESCR).await?)
            .filter_map(|(index, value)| Some((index, text(value)?)))
            .collect();
        let mut names = descriptions.clone();
        names.extend(
            by_index(session.walk(IF_NAME).await?).filter_map(|(index, value)| Some((index, text(value)?))),
        );
        let macs = by_index(session.walk(IF_ADDRESS).await?)
            .filter_map(|(index, value)| Some((index, mac(value)?)))
            .collect();
        let bridge = by_index(session.walk(BRIDGE_PORT_INTERFACE).await?)
            .filter_map(|(port, value)| Some((port, u64::try_from(number(value)?).ok()?)))
            .collect();
        let descriptions = descriptions.into_iter().map(|(index, text)| (text, index)).collect();
        Ok(Self { names, descriptions, macs, bridge })
    }

    fn interface(&self, index: u64) -> Option<String> {
        self.names.get(&index).cloned()
    }

    fn bridge_port(&self, port: u64) -> String {
        self.bridge.get(&port).and_then(|index| self.interface(*index)).unwrap_or_else(|| port.to_string())
    }

    /// LLDP numbers ports as it likes, so the names it gives are compared first.
    fn lldp_port(&self, number: u64, id: Option<Data>, description: Option<String>) -> String {
        if let Some(Data::Bytes(bytes)) = &id
            && let Some(mac) = format_mac(bytes)
            && let Some((index, _)) = self.macs.iter().find(|(_, known)| **known == mac)
            && let Some(name) = self.interface(*index)
        {
            return name;
        }
        let id = id.and_then(text);
        for candidate in [&id, &description].into_iter().flatten() {
            if self.names.values().any(|name| name == candidate) {
                return candidate.clone();
            }
            if let Some(name) = self.descriptions.get(candidate).and_then(|index| self.interface(*index)) {
                return name;
            }
        }
        id.or(description).unwrap_or_else(|| self.bridge_port(number))
    }
}

async fn forwarding_table(
    session: &mut Session,
    names: &Ports,
) -> Result<Vec<(String, Vec<String>)>, Failure> {
    // With VLANs, the index starts with the VLAN.
    for (ports, statuses) in [(VLAN_FDB_PORT, VLAN_FDB_STATUS), (FDB_PORT, FDB_STATUS)] {
        let rows = session.walk(ports).await?;
        if rows.is_empty() {
            continue;
        }
        let statuses: HashMap<Vec<u64>, Data> = session.walk(statuses).await?.into_iter().collect();
        let mut table: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (index, port) in rows {
            let is_learned = statuses.get(&index).is_none_or(|status| *status == Data::Number(LEARNED));
            let port = number(port).and_then(|port| u64::try_from(port).ok()).filter(|port| *port > 0);
            let station = index.len().checked_sub(6).and_then(|start| mac_from_index(&index[start..]));
            if let (true, Some(port), Some(station)) = (is_learned, port, station) {
                table.entry(names.bridge_port(port)).or_default().insert(station);
            }
        }
        return Ok(table.into_iter().map(|(port, macs)| (port, macs.into_iter().collect())).collect());
    }
    Ok(vec![])
}

type Neighbors = Vec<(Option<String>, RemoteDevice, bool)>;

async fn lldp(session: &mut Session, names: &Ports) -> Result<Neighbors, Failure> {
    let mut column = async |number: u64| -> Result<HashMap<Vec<u64>, Data>, Failure> {
        let mut oid = LLDP_REMOTE.to_vec();
        oid.push(number);
        Ok(session.walk(&oid).await?.into_iter().collect())
    };
    let chassis = column(5).await?;
    if chassis.is_empty() {
        return Ok(vec![]);
    }
    let chassis_types = column(4).await?;
    let (port_types, port_ids, port_texts) = (column(6).await?, column(7).await?, column(8).await?);
    let (system_names, capabilities) = (column(9).await?, column(12).await?);
    let local_ids: HashMap<_, _> = session.walk(LLDP_LOCAL_PORT).await?.into_iter().collect();
    let local_texts: HashMap<_, _> = session.walk(LLDP_LOCAL_PORT_DESCR).await?.into_iter().collect();
    // The index continues with the address: type, length, and the address itself.
    let addresses: HashMap<Vec<u64>, Ipv4Addr> = session
        .walk(LLDP_REMOTE_ADDRESS)
        .await?
        .into_iter()
        .filter_map(|(index, _)| match index[..] {
            [time, port, remote, IPV4, 4, a, b, c, d] => {
                let bytes = [a, b, c, d].map(|part| u8::try_from(part).ok());
                let [Some(a), Some(b), Some(c), Some(d)] = bytes else { return None };
                Some((vec![time, port, remote], Ipv4Addr::new(a, b, c, d)))
            }
            _ => None,
        })
        .collect();

    let is = |types: &HashMap<Vec<u64>, Data>, index: &Vec<u64>, wanted: i64| {
        types.get(index) == Some(&Data::Number(wanted))
    };
    let found = chassis.into_iter().filter_map(|(index, id)| {
        let [_, local, _] = index[..] else { return None };
        let mac = if is(&chassis_types, &index, SUBTYPE_MAC_CHASSIS) { mac(id.clone()) } else { None };
        let name = system_names.get(&index).cloned().and_then(text);
        let port_id = port_ids.get(&index).cloned();
        let port = if is(&port_types, &index, SUBTYPE_MAC_PORT) {
            // A MAC address is a poor name for a port; the description is usually readable.
            port_texts.get(&index).cloned().and_then(text).or_else(|| port_id.and_then(self::mac))
        } else {
            port_id.and_then(text)
        };
        let bits = match capabilities.get(&index) {
            // SNMP sends the first capability as the highest bit.
            Some(Data::Bytes(bytes)) => bytes.first().map_or(0, |byte| byte.reverse_bits().into()),
            _ => 0,
        };
        let remote = RemoteDevice {
            name: name.or_else(|| if mac.is_none() { text(id) } else { None }),
            mac,
            ip: addresses.get(&index).copied(),
            port,
            category: role_from_capabilities(bits),
        };
        let local_text = local_texts.get(&vec![local]).cloned().and_then(text);
        let local_port = names.lldp_port(local, local_ids.get(&vec![local]).cloned(), local_text);
        Some((Some(local_port), remote, false))
    });
    Ok(found.collect())
}

async fn cdp(session: &mut Session, names: &Ports) -> Result<Neighbors, Failure> {
    let mut column = async |number: u64| -> Result<HashMap<Vec<u64>, Data>, Failure> {
        let mut oid = CDP_CACHE.to_vec();
        oid.push(number);
        Ok(session.walk(&oid).await?.into_iter().collect())
    };
    let devices = column(6).await?;
    if devices.is_empty() {
        return Ok(vec![]);
    }
    let (addresses, ports) = (column(4).await?, column(7).await?);
    let found = devices.into_iter().filter_map(|(index, name)| {
        let remote = RemoteDevice {
            mac: None,
            ip: addresses.get(&index).and_then(address),
            name: text(name),
            port: ports.get(&index).cloned().and_then(text),
            category: DeviceCategory::Unknown,
        };
        Some((names.interface(*index.first()?), remote, true))
    });
    Ok(found.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_need_a_clear_statement() {
        let category = |services, forwards, ports| role(services, forwards, ports).map(|(role, _)| role);
        assert_eq!(category(Some(2), false, Some(24)), Some(DeviceCategory::Switch));
        assert_eq!(category(Some(6), true, Some(48)), Some(DeviceCategory::Switch));
        assert_eq!(category(Some(78), true, None), Some(DeviceCategory::Router));
        // A Linux server with containers forwards packets and has small bridges.
        assert_eq!(category(Some(72), true, Some(2)), None);
        assert_eq!(category(None, true, Some(24)), None);
    }

    #[test]
    fn lldp_ports_get_the_same_name_as_bridge_ports() {
        let ports = Ports {
            names: [(5, "ge5".into()), (6, "ge6".into())].into(),
            descriptions: [("Port 5".into(), 5), ("Port 6".into(), 6)].into(),
            macs: [(6, "00:00:5e:00:53:06".into())].into(),
            bridge: [(1, 5)].into(),
        };
        let bytes = |text: &[u8]| Some(Data::Bytes(text.to_vec()));
        assert_eq!(ports.lldp_port(9, bytes(b"ge5"), None), "ge5");
        assert_eq!(ports.lldp_port(9, None, Some("Port 5".into())), "ge5");
        assert_eq!(ports.lldp_port(9, bytes(&[0, 0, 0x5e, 0, 0x53, 6]), None), "ge6");
        assert_eq!(ports.lldp_port(1, None, None), "ge5");
        assert_eq!(ports.lldp_port(7, bytes(b"uplink"), None), "uplink");
        assert_eq!(ports.bridge_port(3), "3");
    }

    #[test]
    fn broken_addresses_are_ignored() {
        assert_eq!(mac_from_index(&[0, 0, 94, 0, 83, 1]).as_deref(), Some("00:00:5e:00:53:01"));
        assert_eq!(mac_from_index(&[0, 0, 94, 0, 83, 256]), None);
        assert_eq!(mac(Data::Bytes(vec![0; 6])), None);
        assert_eq!(address(&Data::Bytes(vec![192, 0, 2])), None);
    }
}
