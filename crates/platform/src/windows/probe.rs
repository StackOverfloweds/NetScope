//! Host probing through the IP Helper API, which needs no administrator rights.
#![allow(unsafe_code)]

use std::{
    net::Ipv4Addr,
    ptr,
    time::{Duration, Instant},
};

use netscope_application::ports::{HopReply, Neighbor, ProbeSession, ScanScope};
use netscope_domain::network::ProbeWarning;
use tokio::task::spawn_blocking;
use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    NetworkManagement::IpHelper::{
        ICMP_ECHO_REPLY, IP_OPTION_INFORMATION, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho2Ex, SendARP,
    },
};

const IP_SUCCESS: u32 = 0;
const IP_PACKET_TOO_BIG: u32 = 11009;
const IP_TTL_EXPIRED_TRANSIT: u32 = 11013;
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

fn options(ttl: u8, flags: u8) -> IP_OPTION_INFORMATION {
    IP_OPTION_INFORMATION { Ttl: ttl, Tos: 0, Flags: flags, OptionsSize: 0, OptionsData: ptr::null_mut() }
}

/// The first reply, which may come from a router on the way.
struct Reply {
    status: u32,
    from: Ipv4Addr,
    rtt: Duration,
}

fn send_echo(
    source: Ipv4Addr,
    ip: Ipv4Addr,
    options: Option<IP_OPTION_INFORMATION>,
    payload: &[u8],
    timeout: Duration,
) -> Option<Reply> {
    // Room for one reply, its payload, and the 8 bytes Windows asks for on ICMP errors. `u64`
    // elements give the buffer the alignment the reply structure needs.
    let mut buffer = vec![0_u64; (size_of::<ICMP_ECHO_REPLY>() + payload.len() + 8 + 16).div_ceil(8)];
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
            payload.as_ptr().cast(),
            payload.len() as u16,
            options.as_ref().map_or(ptr::null(), ptr::from_ref),
            buffer.as_mut_ptr().cast(),
            size_of_val(buffer.as_slice()) as u32,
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
    let rtt = match reply.RoundTripTime {
        0 => elapsed.min(Duration::from_micros(999)),
        milliseconds => Duration::from_millis(milliseconds.into()),
    };
    Some(Reply { status: reply.Status, from: Ipv4Addr::from(reply.Address.to_ne_bytes()), rtt })
}

fn echo(source: Ipv4Addr, ip: Ipv4Addr, timeout: Duration) -> Option<Duration> {
    // An "unreachable" message from a router also counts as a reply.
    send_echo(source, ip, None, &PAYLOAD, timeout)
        .filter(|reply| reply.status == IP_SUCCESS && reply.from == ip)
        .map(|reply| reply.rtt)
}

/// Sends unsplittable packets of 1500 and 1480 bytes. Only the larger one is refused before PPPoE.
pub fn pppoe_router(source: Ipv4Addr, target: Ipv4Addr, timeout: Duration) -> Option<Ipv4Addr> {
    const MOST_ROUTERS: u8 = 64;
    const DO_NOT_SPLIT: u8 = 2;
    /// IP and ICMP.
    const HEADERS: usize = 28;
    let send = |size: usize| {
        let options = Some(options(MOST_ROUTERS, DO_NOT_SPLIT));
        send_echo(source, target, options, &vec![0; size - HEADERS], timeout)
    };
    let refusal = send(1500).filter(|reply| reply.status == IP_PACKET_TOO_BIG)?;
    // Windows itself refuses when it remembers the size, which does not tell who is responsible.
    let is_router = refusal.from != source && !refusal.from.is_unspecified();
    let passes = send(1480).is_some_and(|reply| reply.status == IP_SUCCESS);
    (is_router && passes).then_some(refusal.from)
}

pub fn hop(source: Ipv4Addr, target: Ipv4Addr, ttl: u8, timeout: Duration) -> Option<HopReply> {
    let reply = send_echo(source, target, Some(options(ttl, 0)), &PAYLOAD, timeout)?;
    matches!(reply.status, IP_SUCCESS | IP_TTL_EXPIRED_TRANSIT).then_some(HopReply {
        from: reply.from,
        reached_target: reply.status == IP_SUCCESS,
        rtt: reply.rtt,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pings_this_computer() {
        assert!(
            hop(Ipv4Addr::LOCALHOST, Ipv4Addr::LOCALHOST, 1, Duration::from_secs(1))
                .is_some_and(|reply| reply.reached_target)
        );
        assert!(echo(Ipv4Addr::LOCALHOST, Ipv4Addr::LOCALHOST, Duration::from_secs(1)).is_some());
    }
}
