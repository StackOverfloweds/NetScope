#![allow(unsafe_code)]

use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    ptr, slice,
};

use ipnet::IpNet;
use netscope_domain::network::Route;
use windows_sys::Win32::{
    NetworkManagement::IpHelper::{
        FreeMibTable, GetIpForwardTable2, GetIpInterfaceEntry, InitializeIpInterfaceEntry,
        MIB_IPFORWARD_ROW2, MIB_IPFORWARD_TABLE2, MIB_IPINTERFACE_ROW,
    },
    Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_INET},
};

/// Returns the unicast routes, or the Windows error code.
pub fn read() -> Result<Vec<Route>, u32> {
    let mut table: *mut MIB_IPFORWARD_TABLE2 = ptr::null_mut();
    // SAFETY: `table` is a valid out pointer.
    let code = unsafe { GetIpForwardTable2(AF_UNSPEC, &mut table) };
    if code != 0 {
        return Err(code);
    }
    // SAFETY: on success the table holds `NumEntries` rows and stays valid until FreeMibTable.
    let routes = unsafe {
        let rows = slice::from_raw_parts(ptr::addr_of!((*table).Table).cast(), (*table).NumEntries as usize);
        let routes = rows.iter().filter_map(parse).collect();
        FreeMibTable(table.cast());
        routes
    };
    Ok(routes)
}

fn parse(row: &MIB_IPFORWARD_ROW2) -> Option<Route> {
    let address = ip(&row.DestinationPrefix.Prefix)?;
    let is_broadcast = address == IpAddr::V4(Ipv4Addr::BROADCAST);
    if row.Loopback != 0 || address.is_multicast() || is_broadcast {
        return None;
    }
    Some(Route {
        destination: IpNet::new(address, row.DestinationPrefix.PrefixLength).ok()?.to_string(),
        gateway: ip(&row.NextHop).filter(|gateway| !gateway.is_unspecified()),
        interface_index: row.InterfaceIndex,
        interface_name: None,
        // Windows compares the sum of both metrics, as `route print` shows.
        metric: row.Metric.saturating_add(interface_metric(row)),
        table: None,
    })
}

fn interface_metric(route: &MIB_IPFORWARD_ROW2) -> u32 {
    // SAFETY: the row is plain data, initialized by the call Windows provides for it, and
    // `si_family` is valid for every SOCKADDR_INET.
    unsafe {
        let mut row: MIB_IPINTERFACE_ROW = std::mem::zeroed();
        InitializeIpInterfaceEntry(&mut row);
        row.Family = route.DestinationPrefix.Prefix.si_family;
        row.InterfaceIndex = route.InterfaceIndex;
        if GetIpInterfaceEntry(&mut row) == 0 { row.Metric } else { 0 }
    }
}

fn ip(address: &SOCKADDR_INET) -> Option<IpAddr> {
    // SAFETY: `si_family` says which member of the union is in use.
    unsafe {
        match address.si_family {
            AF_INET => Some(Ipv4Addr::from(u32::from_be(address.Ipv4.sin_addr.S_un.S_addr)).into()),
            AF_INET6 => Some(Ipv6Addr::from(address.Ipv6.sin6_addr.u.Byte).into()),
            _ => None,
        }
    }
}
