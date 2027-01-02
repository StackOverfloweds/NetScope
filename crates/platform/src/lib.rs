//! The only crate that may contain OS-specific code.

mod interface;
mod iperf;

use netscope_application::{
    AppResult,
    ports::{Counters, FrameCapture, HostProbe, NetworkProbe, ScanScope, TrafficMeter},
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

/// Reads everything that arrives at a network card.
pub struct SystemCapture;

impl FrameCapture for SystemCapture {
    type Reader = os::capture::Capture;

    fn open(&self, interface: &str) -> AppResult<Self::Reader> {
        os::capture::open(interface)
    }
}

/// Handles a start as the helper that opens a network card. `None` for a normal start.
pub fn run_as_helper() -> Option<std::process::ExitCode> {
    #[cfg(target_os = "linux")]
    {
        let arguments: Vec<String> = std::env::args().skip(1).collect();
        if let [first, interface] = &arguments[..]
            && first == os::capture::HELPER
        {
            return Some(match os::capture::run_helper(interface) {
                Ok(()) => std::process::ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("{error}");
                    std::process::ExitCode::FAILURE
                }
            });
        }
    }
    None
}

pub use iperf::Iperf3;
pub use os::path::SystemPathProbe;

pub fn hostname() -> Option<String> {
    os::host::hostname().map(|name| name.trim().to_owned()).filter(|name| !name.is_empty())
}
