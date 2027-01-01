//! The only crate that may contain OS-specific code.

mod interface;
mod iperf;

use netscope_application::{
    AppResult,
    ports::{Counters, HostProbe, NetworkProbe, ScanScope, TrafficMeter},
};
use netscope_domain::{
    host::HostInfo,
    network::{NetworkInterface, NetworkState, ProbeWarning},
};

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

/// Finds hosts with normal user rights.
#[derive(Default)]
pub struct SystemHostProbe;

impl HostProbe for SystemHostProbe {
    type Session = os::probe::Session;

    async fn open(&self, scope: &ScanScope) -> (Self::Session, Vec<ProbeWarning>) {
        os::probe::Session::open(scope)
    }
}

/// Reads how much traffic went through an interface.
pub struct SystemTrafficMeter;

impl TrafficMeter for SystemTrafficMeter {
    fn counters(&self, interface: &NetworkInterface) -> Option<Counters> {
        os::traffic::counters(interface)
    }
}

pub use iperf::Iperf3;
pub use os::path::SystemPathProbe;

pub fn hostname() -> Option<String> {
    os::host::hostname().map(|name| name.trim().to_owned()).filter(|name| !name.is_empty())
}
