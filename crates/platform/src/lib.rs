//! The only crate that may contain OS-specific code.

use netscope_domain::host::HostInfo;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as os;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as os;

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
compile_error!("NetScope supports Linux and Windows only");

pub fn host_info() -> HostInfo {
    HostInfo {
        os_family: std::env::consts::OS.to_owned(),
        os_name: os::os_name(),
        arch: std::env::consts::ARCH.to_owned(),
    }
}
