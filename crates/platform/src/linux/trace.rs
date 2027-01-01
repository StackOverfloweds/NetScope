//! Finds routers with UDP packets and the socket error queue, which needs no root.

use std::{
    io::IoSliceMut,
    net::{Ipv4Addr, SocketAddrV4},
    os::fd::AsRawFd,
    time::{Duration, Instant},
};

use netscope_application::ports::HopReply;
use nix::{
    cmsg_space,
    libc::sock_extended_err,
    poll::{PollFd, PollFlags, PollTimeout, poll},
    sys::socket::{ControlMessageOwned, MsgFlags, SockaddrIn, recvmsg, setsockopt, sockopt::Ipv4RecvErr},
};
use rustix::net::sockopt::{Ipv4PathMtuDiscovery, set_ip_mtu_discover};
use socket2::{Domain, Protocol, Socket, Type};
use std::os::fd::AsFd;

/// Ports that traceroute tools use, because nothing listens there.
const FIRST_PORT: u16 = 33434;
const TIME_EXCEEDED: u8 = 11;
const DESTINATION_UNREACHABLE: u8 = 3;
/// Providers use 1492, and sometimes a little less.
const PPPOE_PACKET: std::ops::RangeInclusive<u32> = 1480..=1492;

pub fn hop(
    source: Ipv4Addr,
    target: Ipv4Addr,
    ttl: u8,
    timeout: Duration,
) -> std::io::Result<Option<HopReply>> {
    let socket = std::net::UdpSocket::bind((source, 0))?;
    socket.set_ttl(ttl.into())?;
    setsockopt(&socket, Ipv4RecvErr, &true)?;
    let sent = Instant::now();
    socket.send_to(&[0; 32], SocketAddrV4::new(target, FIRST_PORT + u16::from(ttl)))?;

    Ok(first_error(&socket, timeout)?.and_then(|(error, from)| {
        let is_answer =
            error.ee_type == TIME_EXCEEDED || (error.ee_type == DESTINATION_UNREACHABLE && from == target);
        is_answer.then_some(HopReply { from, reached_target: from == target, rtt: sent.elapsed() })
    }))
}

/// Sends one packet of 1500 bytes that routers may not split, and finds who complains.
pub fn pppoe_router(
    source: Ipv4Addr,
    target: Ipv4Addr,
    timeout: Duration,
) -> std::io::Result<Option<Ipv4Addr>> {
    const FRAGMENTATION_NEEDED: u8 = 4;
    /// 1500 bytes without the headers of IP and UDP.
    const FULL_PACKET: [u8; 1472] = [0; 1472];
    let socket = std::net::UdpSocket::bind((source, 0))?;
    setsockopt(&socket, Ipv4RecvErr, &true)?;
    // "Probe" ignores the packet size that the kernel remembers from earlier connections.
    set_ip_mtu_discover(&socket, Ipv4PathMtuDiscovery::PROBE)?;
    socket.send_to(&FULL_PACKET, SocketAddrV4::new(target, FIRST_PORT))?;
    Ok(first_error(&socket, timeout)?.and_then(|(error, from)| {
        let is_narrow = error.ee_type == DESTINATION_UNREACHABLE && error.ee_code == FRAGMENTATION_NEEDED;
        (is_narrow && PPPOE_PACKET.contains(&error.ee_info)).then_some(from)
    }))
}

/// The first ICMP error for what the socket sent, and who reported it.
fn first_error(
    socket: &std::net::UdpSocket,
    timeout: Duration,
) -> std::io::Result<Option<(sock_extended_err, Ipv4Addr)>> {
    let deadline = Instant::now() + timeout;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let wait = PollTimeout::try_from(left).unwrap_or(PollTimeout::MAX);
        // Errors are always reported, so no events need to be asked for.
        if left.is_zero() || poll(&mut [PollFd::new(socket.as_fd(), PollFlags::empty())], wait)? == 0 {
            return Ok(None);
        }
        let mut data = [0_u8; 64];
        let mut parts = [IoSliceMut::new(&mut data)];
        let mut control = cmsg_space!(sock_extended_err, nix::libc::sockaddr_in);
        let flags = MsgFlags::MSG_ERRQUEUE | MsgFlags::MSG_DONTWAIT;
        let message = match recvmsg::<SockaddrIn>(socket.as_raw_fd(), &mut parts, Some(&mut control), flags) {
            Ok(message) => message,
            Err(nix::errno::Errno::EAGAIN) => continue,
            Err(error) => return Err(error.into()),
        };
        for part in message.cmsgs()? {
            if let ControlMessageOwned::Ipv4RecvErr(error, Some(from)) = part {
                return Ok(Some((error, Ipv4Addr::from(u32::from_be(from.sin_addr.s_addr)))));
            }
        }
    }
}

/// Sends one ping that may pass `ttl` routers. The kernel fills in the identifier and the checksum.
pub fn reaches(
    source: Ipv4Addr,
    target: Ipv4Addr,
    ttl: u8,
    timeout: Duration,
) -> std::io::Result<Option<Duration>> {
    const ECHO_REQUEST: u8 = 8;
    const ECHO_REPLY: u8 = 0;
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::ICMPV4))?;
    socket.bind(&SocketAddrV4::new(source, 0).into())?;
    socket.connect(&SocketAddrV4::new(target, 0).into())?;
    socket.set_ttl_v4(ttl.into())?;
    socket.set_read_timeout(Some(timeout))?;
    let mut request = [0_u8; 40];
    request[0] = ECHO_REQUEST;
    let sent = Instant::now();
    socket.send(&request)?;
    let mut reply = [0_u8; 64];
    // No answer, or a router that reports an error, both mean that the target was not reached.
    let length = std::io::Read::read(&mut &socket, &mut reply).unwrap_or(0);
    Ok((length > 0 && reply[0] == ECHO_REPLY).then(|| sent.elapsed()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn this_computer_answers_for_itself() {
        let home = Ipv4Addr::LOCALHOST;
        // Containers may forbid pings, which is reported as an error.
        assert_ne!(reaches(home, home, 1, Duration::from_secs(1)).ok(), Some(None));
        let reply = hop(home, home, 1, Duration::from_secs(1)).unwrap();
        assert_eq!(reply.map(|reply| (reply.from, reply.reached_target)), Some((home, true)));
    }
}
