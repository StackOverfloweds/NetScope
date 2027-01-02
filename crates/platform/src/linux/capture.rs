//! Reads all frames of a network card. Only opening it needs an administrator.
#![allow(unsafe_code)]

use std::{io, os::fd::AsRawFd, time::Duration};

use netscope_application::{
    AppError, AppResult, ErrorCode,
    ports::{Frame, FrameReader},
};
use nix::{
    libc::{self, c_int, c_void, socklen_t},
    net::if_::if_nametoindex,
};
use socket2::{Domain, Protocol, Socket, Type};

use super::helper::{self, Purpose};

/// First argument that turns the program into the helper.
pub const HELPER: &str = "open-capture";
const WAIT: Duration = Duration::from_millis(200);
const QUEUE: usize = 64 << 20;

pub struct Capture {
    socket: Socket,
}

pub fn open(interface: &str) -> AppResult<Capture> {
    let socket = match open_socket(interface) {
        Err(error) if matches!(error.kind(), io::ErrorKind::PermissionDenied) => ask_helper(interface)?,
        opened => opened.map_err(|error| {
            AppError::new(
                ErrorCode::ActivityFailed,
                format!("The traffic of {interface} could not be read: {error}"),
            )
        })?,
    };
    socket
        .set_read_timeout(Some(WAIT))
        .map_err(|error| AppError::new(ErrorCode::Internal, error.to_string()))?;
    Ok(Capture { socket })
}

fn check(result: c_int) -> io::Result<()> {
    if result == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

fn set<T>(socket: &Socket, level: c_int, option: c_int, value: &T) -> io::Result<()> {
    let length = size_of::<T>() as socklen_t;
    // SAFETY: the pointer and the length describe `value`, which lives during the call.
    check(unsafe {
        libc::setsockopt(socket.as_raw_fd(), level, option, std::ptr::from_ref(value).cast(), length)
    })
}

fn open_socket(interface: &str) -> io::Result<Socket> {
    let index = c_int::try_from(if_nametoindex(interface)?).map_err(io::Error::other)?;
    // Without a protocol, nothing arrives before the socket belongs to the card.
    let socket = Socket::new(Domain::PACKET, Type::RAW, Some(Protocol::from(0)))?;
    // Above the normal limit for an administrator.
    if set(&socket, libc::SOL_SOCKET, libc::SO_RCVBUFFORCE, &(QUEUE as c_int)).is_err() {
        let _ = socket.set_recv_buffer_size(QUEUE);
    }
    let all = libc::packet_mreq {
        mr_ifindex: index,
        mr_type: libc::PACKET_MR_PROMISC as u16,
        mr_alen: 0,
        mr_address: [0; 8],
    };
    set(&socket, libc::SOL_PACKET, libc::PACKET_ADD_MEMBERSHIP, &all)?;
    // SAFETY: zero is valid for every field of this plain structure.
    let mut address: libc::sockaddr_ll = unsafe { std::mem::zeroed() };
    address.sll_family = libc::AF_PACKET as u16;
    address.sll_protocol = (libc::ETH_P_ALL as u16).to_be();
    address.sll_ifindex = index;
    let length = size_of::<libc::sockaddr_ll>() as socklen_t;
    // SAFETY: the pointer and the length describe `address`, which lives during the call.
    check(unsafe { libc::bind(socket.as_raw_fd(), std::ptr::from_ref(&address).cast(), length) })?;
    Ok(socket)
}

/// Runs as root, for a moment.
pub fn run_helper(interface: &str) -> io::Result<()> {
    helper::hand_over(&[open_socket(interface)?.as_raw_fd()])
}

fn ask_helper(interface: &str) -> AppResult<Socket> {
    let failure = format!("The traffic of {interface} could not be read, although it was permitted");
    let failed = || AppError::new(ErrorCode::ActivityFailed, failure.clone());
    let program = std::env::current_exe().map_err(|_| failed())?;
    let purpose = Purpose { action: "read the traffic", failure: failed() };
    let sockets = helper::ask(&program, &[HELPER, interface], purpose)?;
    sockets.into_iter().next().map(Socket::from).ok_or_else(failed)
}

impl FrameReader for Capture {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<Option<Frame>> {
        // SAFETY: the pointer and the length describe `buffer`, which lives during the call.
        let length = unsafe {
            libc::recv(
                self.socket.as_raw_fd(),
                buffer.as_mut_ptr().cast::<c_void>(),
                buffer.len(),
                libc::MSG_TRUNC,
            )
        };
        match usize::try_from(length) {
            // The length of the whole frame, also if only its start fits.
            Ok(length) => Ok(Some(Frame { captured: length.min(buffer.len()), length })),
            Err(_) => match io::Error::last_os_error() {
                error if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => {
                    Ok(None)
                }
                error => Err(error),
            },
        }
    }

    fn missed(&mut self) -> u64 {
        let mut statistics = libc::tpacket_stats { tp_packets: 0, tp_drops: 0 };
        let mut length = size_of::<libc::tpacket_stats>() as socklen_t;
        // SAFETY: the pointers describe two local variables. Reading also resets the numbers.
        let result = unsafe {
            libc::getsockopt(
                self.socket.as_raw_fd(),
                libc::SOL_PACKET,
                libc::PACKET_STATISTICS,
                std::ptr::from_mut(&mut statistics).cast(),
                &mut length,
            )
        };
        if result == 0 { statistics.tp_drops.into() } else { 0 }
    }
}
