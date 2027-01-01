//! The only crate that may contain OS-specific code.

mod interface;

use netscope_application::{AppResult, ports::NetworkProbe};
use netscope_domain::{host::HostInfo, network::NetworkState};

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
        os_name: os::host::os_name(),
        arch: std::env::consts::ARCH.to_owned(),
    }
}

/// Reads interfaces and routes with normal user rights.
#[derive(Default)]
pub struct SystemNetworkProbe {
    source: os::network::NetworkSource,
}

impl NetworkProbe for SystemNetworkProbe {
    async fn read(&self) -> AppResult<NetworkState> {
        self.source.read().await
    }
}
