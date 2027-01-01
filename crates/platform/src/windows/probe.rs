//! Host probing through the IP Helper API, which needs no administrator rights.
#![allow(unsafe_code)]

use std::{
    net::Ipv4Addr,
    ptr,
    time::{Duration, Instant},
};

use netscope_application::ports::{Neighbor, ProbeSession, ScanScope};
use netscope_domain::network::ProbeWarning;
use tokio::task::spawn_blocking;
use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    NetworkManagement::IpHelper::{
        ICMP_ECHO_REPLY, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho2Ex, SendARP,
    },
};

const PAYLOAD: [u8; 32] = [0; 32];

pub struct Session {
    source: Ipv4Addr,
}

impl Session {
    pub fn open(scope: &ScanScope) -> (Self, Vec<ProbeWarning>) {
        (Self { source: scope.source }, vec![])
    }
}

impl ProbeSession for Session {
    async fn ping(&self, ip: Ipv4Addr, timeout: Duration) -> Option<Duration> {
        let source = self.source;
        spawn_blocking(move || echo(source, ip, timeout)).await.ok().flatten()
    }

    async fn solicit(&self, ip: Ipv4Addr) -> Option<String> {
        let source = self.source;
        spawn_blocking(move || resolve_mac(source, ip)).await.ok().flatten()
    }

    /// `solicit` already returns the answer on Windows.
    async fn neighbors(&self) -> Vec<Neighbor> {
        vec![]
    }
}

/// Addresses are passed in network byte order.
fn raw(ip: Ipv4Addr) -> u32 {
    u32::from_ne_bytes(ip.octets())
}

fn resolve_mac(source: Ipv4Addr, ip: Ipv4Addr) -> Option<String> {
    let mut mac = [0_u8; 8];
    let mut length = mac.len() as u32;
    // SAFETY: `mac` is writable for `length` bytes, and both outlive the call.
    let code = unsafe { SendARP(raw(ip), raw(source), mac.as_mut_ptr().cast(), &mut length) };
    (code == 0 && length == 6)
        .then(|| mac[..6].iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":"))
}

fn echo(source: Ipv4Addr, ip: Ipv4Addr, timeout: Duration) -> Option<Duration> {
    // Room for one reply, its payload, and the 8 bytes Windows asks for on ICMP errors. `u64`
    // elements give the buffer the alignment the reply structure needs.
    let mut buffer = [0_u64; (size_of::<ICMP_ECHO_REPLY>() + PAYLOAD.len() + 8 + 16).div_ceil(8)];
    let started = Instant::now();
    // SAFETY: the handle is checked and closed once. All pointers are valid for the sizes given, and
    // without an event or callback the call only returns after it is done with them.
    let replies = unsafe {
        let handle = IcmpCreateFile();
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        let replies = IcmpSendEcho2Ex(
            handle,
            ptr::null_mut(),
            None,
            ptr::null(),
            raw(source),
            raw(ip),
            PAYLOAD.as_ptr().cast(),
            PAYLOAD.len() as u16,
            ptr::null(),
            buffer.as_mut_ptr().cast(),
            size_of_val(&buffer) as u32,
            u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX),
        );
        IcmpCloseHandle(handle);
        replies
    };
    let elapsed = started.elapsed();
    if replies == 0 {
        return None;
    }
    // SAFETY: at least one reply was written to the start of the aligned buffer.
    let reply = unsafe { &*buffer.as_ptr().cast::<ICMP_ECHO_REPLY>() };
    // Status 0 is success; an "unreachable" message from a router also counts as a reply.
    (reply.Status == 0 && reply.Address == raw(ip)).then(|| match reply.RoundTripTime {
        0 => elapsed.min(Duration::from_micros(999)),
        milliseconds => Duration::from_millis(milliseconds.into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pings_this_computer() {
        assert!(echo(Ipv4Addr::LOCALHOST, Ipv4Addr::LOCALHOST, Duration::from_secs(1)).is_some());
    }
}
