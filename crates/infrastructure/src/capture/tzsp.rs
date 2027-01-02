//! The protocol in which MikroTik routers send copies of packets to another computer.

use std::{
    io,
    net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket},
    time::{Duration, Instant},
};

use netscope_application::ports::{Frame, FrameReader};
use socket2::SockRef;
use tokio::sync::watch;

pub const PORT: u16 = 37008;
const WAIT: Duration = Duration::from_millis(200);
/// After that, a router further away may take over.
const SILENT: Duration = Duration::from_secs(30);
const QUEUE: usize = 16 << 20;

pub struct Receiver {
    socket: UdpSocket,
    /// Nearest first. Others could invent traffic.
    routers: Vec<IpAddr>,
    /// Which one is read, and when it last sent something.
    current: Option<(IpAddr, Instant)>,
    speaker: watch::Sender<Option<IpAddr>>,
    message: Vec<u8>,
}

impl Receiver {
    pub fn open(address: Ipv4Addr, port: u16, routers: Vec<IpAddr>) -> io::Result<Self> {
        let socket = UdpSocket::bind((address, port))?;
        socket.set_read_timeout(Some(WAIT))?;
        // The system may allow less.
        let _ = SockRef::from(&socket).set_recv_buffer_size(QUEUE);
        Ok(Self {
            socket,
            routers,
            current: None,
            speaker: watch::Sender::new(None),
            message: vec![0; 65_535],
        })
    }

    /// Whose copies are read.
    pub fn speaker(&self) -> watch::Receiver<Option<IpAddr>> {
        self.speaker.subscribe()
    }

    /// Two routers in a row copy the same traffic, so only the nearest one that sends counts.
    fn accepts(&mut self, from: IpAddr, now: Instant) -> bool {
        let place = |ip: IpAddr| self.routers.iter().position(|router| *router == ip);
        let Some(own) = place(from) else { return false };
        let is_behind = self.current.is_some_and(|(current, at)| {
            place(current).is_some_and(|current| current < own) && now.duration_since(at) < SILENT
        });
        if is_behind {
            return false;
        }
        if self.current.is_none_or(|(current, _)| current != from) {
            self.speaker.send_replace(Some(from));
        }
        self.current = Some((from, now));
        true
    }
}

impl FrameReader for Receiver {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<Option<Frame>> {
        use io::ErrorKind::{ConnectionReset, Interrupted, TimedOut, WouldBlock};
        let (length, from): (usize, SocketAddr) = match self.socket.recv_from(&mut self.message) {
            Ok(received) => received,
            Err(error) if matches!(error.kind(), TimedOut | WouldBlock | Interrupted | ConnectionReset) => {
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        let frame =
            self.accepts(from.ip(), Instant::now()).then(|| content(&self.message[..length])).flatten();
        let Some(frame) = frame else { return Ok(None) };
        let captured = frame.len().min(buffer.len());
        buffer[..captured].copy_from_slice(&frame[..captured]);
        Ok(Some(Frame { captured, length: frame.len() }))
    }

    fn missed(&mut self) -> u64 {
        0
    }
}

/// The Ethernet frame behind the header and its fields.
fn content(message: &[u8]) -> Option<&[u8]> {
    const ETHERNET: [u8; 2] = [0, 1];
    let (header, mut rest) = message.split_at_checked(4)?;
    // Version 1. Types 0 and 1 carry a packet.
    if header[0] != 1 || header[1] > 1 || header[2..] != ETHERNET {
        return None;
    }
    loop {
        match *rest.first()? {
            0 => rest = &rest[1..],
            1 => return Some(&rest[1..]),
            _ => {
                let length = usize::from(*rest.get(1)?);
                rest = rest.get(2 + length..)?;
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_router_that_sends_is_read() {
        let [near, far, other] = [1, 2, 3].map(|last| IpAddr::from([127, 0, 0, last]));
        let mut receiver = Receiver::open(Ipv4Addr::LOCALHOST, 0, vec![near, far]).unwrap();
        let (speaker, start) = (receiver.speaker(), Instant::now());
        assert!(!receiver.accepts(other, start));
        assert!(receiver.accepts(far, start));
        assert_eq!(*speaker.borrow(), Some(far));
        assert!(receiver.accepts(near, start));
        assert!(!receiver.accepts(far, start));
        assert!(receiver.accepts(far, start + SILENT));
    }

    #[test]
    fn finds_the_frame_behind_all_fields() {
        assert_eq!(content(&[1, 0, 0, 1, 1, 7, 8]), Some(&[7, 8][..]));
        assert_eq!(content(&[1, 0, 0, 1, 0, 10, 2, 9, 9, 1, 7]), Some(&[7][..]));
        for damaged in
            [&[][..], &[1, 0], &[2, 0, 0, 1, 1, 7], &[1, 0, 0, 18, 1, 7], &[1, 0, 0, 1, 10, 200, 1]]
        {
            assert_eq!(content(damaged), None);
        }
    }
}
