//! Opens port 53 for the DNS server of NetScope, and no other port, and only for NetScope.

use std::{
    io,
    net::{Ipv4Addr, TcpListener, UdpSocket},
    os::fd::AsRawFd,
    path::{Path, PathBuf},
};

use netscope_application::{AppError, AppResult, ErrorCode, ports::DnsSockets};

use super::helper::{self, Purpose};

/// First argument that turns the program into the helper.
pub const HELPER: &str = "open-dns";
const PORT: u16 = 53;
/// The packages install this starter with a polkit rule, so that it needs no password.
const INSTALLED: &str = "/usr/bin/netscope";
const STARTER: &str = "/usr/lib/netscope/open-dns";

pub fn open(address: Ipv4Addr) -> AppResult<DnsSockets> {
    let failed = || {
        AppError::new(ErrorCode::ActivityFailed, format!("Port {PORT} could not be opened on {address}"))
            .with_remediation("Another program may be a DNS server already. Stop it, and try again.")
    };
    let own = std::env::current_exe().map_err(|_| failed())?;
    let ip = address.to_string();
    let (program, arguments) = match own.as_path() == Path::new(INSTALLED) && Path::new(STARTER).exists() {
        true => (PathBuf::from(STARTER), vec![ip.as_str()]),
        false => (own, vec![HELPER, &ip]),
    };
    let purpose = Purpose { action: "be a DNS server (port 53)", failure: failed() };
    let sockets = helper::ask(&program, &arguments, purpose)?;
    let [udp, tcp] = <[_; 2]>::try_from(sockets).map_err(|_| failed())?;
    Ok(DnsSockets { udp: UdpSocket::from(udp), tcp: TcpListener::from(tcp) })
}

/// Runs as root, for a moment.
pub fn run_helper(address: &str) -> io::Result<()> {
    let refused = |message: &str| io::Error::new(io::ErrorKind::PermissionDenied, message.to_owned());
    // pkexec becomes this process, so the parent is the program that asked.
    let caller = std::fs::read_link(format!("/proc/{}/exe", std::os::unix::process::parent_id()))?;
    if caller != std::env::current_exe()? {
        return Err(refused("only NetScope may ask for this"));
    }
    let address: Ipv4Addr = address.parse().map_err(io::Error::other)?;
    if address.is_unspecified() || address.is_loopback() {
        return Err(refused("only for one address of a network"));
    }
    let (udp, tcp) = (UdpSocket::bind((address, PORT))?, TcpListener::bind((address, PORT))?);
    helper::hand_over(&[udp.as_raw_fd(), tcp.as_raw_fd()])
}
