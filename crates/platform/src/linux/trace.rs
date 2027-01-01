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
use std::os::fd::AsFd;

/// Ports that traceroute tools use, because nothing listens there.
const FIRST_PORT: u16 = 33434;
const TIME_EXCEEDED: u8 = 11;
const DESTINATION_UNREACHABLE: u8 = 3;

pub fn hop(
    source: Ipv4Addr,
    target: Ipv4Addr,
    ttl: u8,
    timeout: Duration,
) -> std::io::Result<Option<HopReply>> {
    let socket = std::net::UdpSocket::bind((source, 0))?;
    socket.set_ttl(ttl.into())?;
    setsockopt(&socket, Ipv4RecvErr, &true)?;
    socket.send_to(&[0; 32], SocketAddrV4::new(target, FIRST_PORT + u16::from(ttl)))?;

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
                let from = Ipv4Addr::from(u32::from_be(from.sin_addr.s_addr));
                let is_answer = error.ee_type == TIME_EXCEEDED
                    || (error.ee_type == DESTINATION_UNREACHABLE && from == target);
                return Ok(is_answer.then_some(HopReply { from, reached_target: from == target }));
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn this_computer_answers_for_itself() {
        let home = Ipv4Addr::LOCALHOST;
        let reply = hop(home, home, 1, Duration::from_secs(1)).unwrap();
        assert_eq!(reply, Some(HopReply { from: home, reached_target: true }));
    }
}
