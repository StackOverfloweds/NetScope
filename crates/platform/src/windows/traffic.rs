#![allow(unsafe_code)]

use netscope_application::ports::Counters;
use netscope_domain::network::NetworkInterface;
use windows_sys::Win32::NetworkManagement::IpHelper::{GetIfEntry2, MIB_IF_ROW2};

pub fn counters(interface: &NetworkInterface) -> Option<Counters> {
    // SAFETY: the struct only has plain fields, for which all zeros is a valid value.
    let mut row: MIB_IF_ROW2 = unsafe { std::mem::zeroed() };
    row.InterfaceIndex = interface.index;
    // SAFETY: `row` is valid for writes, and its index selects the interface.
    (unsafe { GetIfEntry2(&raw mut row) } == 0)
        .then_some(Counters { received: row.InOctets, sent: row.OutOctets })
}
