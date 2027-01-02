//! Reads all frames of a network card. Only opening it needs an administrator, so a short helper
//! process does just that and hands the open socket over. NetScope itself never runs as root.
#![allow(unsafe_code)]

use std::{
    io::{self, IoSlice, IoSliceMut},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
        unix::net::UnixDatagram,
    },
    process::{Command, Stdio},
    time::Duration,
};

use netscope_application::{
    AppError, AppResult, ErrorCode,
    ports::{Frame, FrameReader},
};
use nix::{
    cmsg_space,
    libc::{self, c_int, c_void, socklen_t},
    net::if_::if_nametoindex,
    sys::socket::{ControlMessage, ControlMessageOwned, MsgFlags, recvmsg, sendmsg},
};
use socket2::{Domain, Protocol, Socket, Type};

/// First argument that turns the program into the helper.
pub const HELPER: &str = "open-capture";
const WAIT: Duration = Duration::from_millis(200);
/// The user may have to type a password.
const PERMISSION: Duration = Duration::from_secs(180);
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
    let socket = open_socket(interface)?;
    let sockets = [socket.as_raw_fd()];
    sendmsg::<()>(0, &[IoSlice::new(b"1")], &[ControlMessage::ScmRights(&sockets)], MsgFlags::empty(), None)?;
    Ok(())
}

fn ask_helper(interface: &str) -> AppResult<Socket> {
    let failed = |message: String| AppError::new(ErrorCode::ActivityFailed, message);
    let internal =
        |error: io::Error| failed(format!("Permission to read traffic could not be asked: {error}"));
    let program = std::env::current_exe().map_err(internal)?;
    let (own, other) = UnixDatagram::pair().map_err(internal)?;
    let mut helper = Command::new("pkexec")
        .arg(program)
        .args([HELPER, interface])
        .stdin(Stdio::from(OwnedFd::from(other)))
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            failed(format!("The permission window could not be opened: {error}"))
                .with_remediation("Install polkit (the program pkexec).")
        })?;
    own.set_read_timeout(Some(WAIT)).map_err(internal)?;
    let started = std::time::Instant::now();
    loop {
        if let Some(socket) = receive(&own).map_err(internal)? {
            let _ = helper.wait();
            return Ok(socket);
        }
        if let Some(status) = helper.try_wait().map_err(internal)? {
            // It may have answered right before it ended.
            if let Some(socket) = receive(&own).map_err(internal)? {
                return Ok(socket);
            }
            return Err(match status.code() {
                Some(126) => failed("Reading the traffic was not permitted".into())
                    .with_remediation("Press Start again, and enter the password of an administrator."),
                Some(127) => failed("Permission to read the traffic was not given".into())
                    .with_remediation(
                        "Your account may not be allowed to do this, or this desktop has no password window (polkit agent).",
                    ),
                _ => {
                    failed(format!("The traffic of {interface} could not be read, although it was permitted"))
                }
            });
        }
        if started.elapsed() > PERMISSION {
            let _ = helper.kill();
            let _ = helper.wait();
            return Err(failed("Nobody answered the permission window".into()));
        }
    }
}

fn receive(channel: &UnixDatagram) -> io::Result<Option<Socket>> {
    let mut byte = [0_u8; 1];
    let mut parts = [IoSliceMut::new(&mut byte)];
    let mut space = cmsg_space!([RawFd; 1]);
    let message =
        match recvmsg::<()>(channel.as_raw_fd(), &mut parts, Some(&mut space), MsgFlags::MSG_CMSG_CLOEXEC) {
            Ok(message) => message,
            Err(nix::Error::EAGAIN | nix::Error::EINTR) => return Ok(None),
            Err(error) => return Err(error.into()),
        };
    for part in message.cmsgs()? {
        if let ControlMessageOwned::ScmRights(sockets) = part
            && let Some(socket) = sockets.first()
        {
            // SAFETY: the kernel just created this descriptor for us, and nobody else owns it.
            return Ok(Some(unsafe { Socket::from_raw_fd(*socket) }));
        }
    }
    Ok(None)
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
