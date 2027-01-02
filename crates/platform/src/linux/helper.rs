//! Some sockets need an administrator. A short helper process opens just those and hands them over, so
//! NetScope itself never runs as root.
#![allow(unsafe_code)]

use std::{
    io::{self, IoSlice, IoSliceMut},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
        unix::net::UnixDatagram,
    },
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use netscope_application::{AppError, AppResult, ErrorCode};
use nix::{
    cmsg_space,
    sys::socket::{ControlMessage, ControlMessageOwned, MsgFlags, recvmsg, sendmsg},
};

const WAIT: Duration = Duration::from_millis(200);
/// The user may have to type a password.
const PERMISSION: Duration = Duration::from_secs(180);
const MOST_SOCKETS: usize = 2;

/// What the messages are about.
pub struct Purpose {
    /// Continues "Permission to ...".
    pub action: &'static str,
    /// When the helper itself failed.
    pub failure: AppError,
}

fn failed(message: String) -> AppError {
    AppError::new(ErrorCode::ActivityFailed, message)
}

/// Runs in the helper, as root.
pub fn hand_over(sockets: &[RawFd]) -> io::Result<()> {
    sendmsg::<()>(0, &[IoSlice::new(b"1")], &[ControlMessage::ScmRights(sockets)], MsgFlags::empty(), None)?;
    Ok(())
}

/// Starts `program` as root. Returns the sockets that it hands over.
pub fn ask(program: &Path, arguments: &[&str], purpose: Purpose) -> AppResult<Vec<OwnedFd>> {
    let action = purpose.action;
    let internal = |error: io::Error| failed(format!("Permission to {action} could not be asked: {error}"));
    let (own, other) = UnixDatagram::pair().map_err(internal)?;
    let mut helper = Command::new("pkexec")
        .arg(program)
        .args(arguments)
        .stdin(Stdio::from(OwnedFd::from(other)))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| {
            failed(format!("The permission window could not be opened: {error}"))
                .with_remediation("Install polkit (the program pkexec).")
        })?;
    own.set_read_timeout(Some(WAIT)).map_err(internal)?;
    let started = Instant::now();
    loop {
        let sockets = receive(&own).map_err(internal)?;
        if !sockets.is_empty() {
            let _ = helper.wait();
            return Ok(sockets);
        }
        if let Some(status) = helper.try_wait().map_err(internal)? {
            // It may have answered right before it ended.
            let sockets = receive(&own).map_err(internal)?;
            if !sockets.is_empty() {
                return Ok(sockets);
            }
            return Err(match status.code() {
                Some(126) => failed(format!("Permission to {action} was refused"))
                    .with_remediation("Press Start again, and enter the password of an administrator."),
                Some(127) => failed(format!("Permission to {action} was not given")).with_remediation(
                    "Your account may not be allowed to do this, or this desktop has no password window (polkit agent).",
                ),
                _ => purpose.failure,
            });
        }
        if started.elapsed() > PERMISSION {
            let _ = helper.kill();
            let _ = helper.wait();
            return Err(failed("Nobody answered the permission window".into()));
        }
    }
}

fn receive(channel: &UnixDatagram) -> io::Result<Vec<OwnedFd>> {
    let mut byte = [0_u8; 1];
    let mut parts = [IoSliceMut::new(&mut byte)];
    let mut space = cmsg_space!([RawFd; MOST_SOCKETS]);
    let message =
        match recvmsg::<()>(channel.as_raw_fd(), &mut parts, Some(&mut space), MsgFlags::MSG_CMSG_CLOEXEC) {
            Ok(message) => message,
            Err(nix::Error::EAGAIN | nix::Error::EINTR) => return Ok(vec![]),
            Err(error) => return Err(error.into()),
        };
    let mut sockets = vec![];
    for part in message.cmsgs()? {
        if let ControlMessageOwned::ScmRights(received) = part {
            // SAFETY: the kernel just created these descriptors for us, and nobody else owns them.
            sockets.extend(received.into_iter().map(|socket| unsafe { OwnedFd::from_raw_fd(socket) }));
        }
    }
    Ok(sockets)
}
