//! Asks hosts on the local network for details about themselves. Everything they send is untrusted.

mod dns;
pub(crate) use dns::reverse_name;
mod mdns;
mod netbios;
mod oui;
mod ports;
mod ssdp;

use std::{net::Ipv4Addr, time::Duration};

use netscope_application::ports::{Announcement, HostInspector, ScanScope};
use netscope_domain::device::OpenPort;

pub struct NetworkInspector {
    own_hostname: Option<String>,
}

impl NetworkInspector {
    pub fn new(own_hostname: Option<String>) -> Self {
        Self { own_hostname }
    }
}

impl HostInspector for NetworkInspector {
    fn own_hostname(&self) -> Option<String> {
        self.own_hostname.clone()
    }

    fn vendor(&self, mac: &str) -> Option<String> {
        oui::vendor(mac).map(str::to_owned)
    }

    async fn mdns(&self, scope: &ScanScope, listen: Duration) -> Vec<Announcement> {
        mdns::listen(scope.source, listen).await.unwrap_or_else(|error| {
            tracing::warn!(%error, "mDNS discovery failed");
            vec![]
        })
    }

    async fn ssdp(&self, scope: &ScanScope, listen: Duration) -> Vec<Announcement> {
        ssdp::search(scope.source, listen).await.unwrap_or_else(|error| {
            tracing::warn!(%error, "SSDP discovery failed");
            vec![]
        })
    }

    async fn dns_name(&self, scope: &ScanScope, ip: Ipv4Addr) -> Option<String> {
        dns::name(scope, ip).await
    }

    async fn netbios_name(&self, scope: &ScanScope, ip: Ipv4Addr) -> Option<String> {
        netbios::name(scope.source, ip).await
    }

    async fn open_port(
        &self,
        scope: &ScanScope,
        ip: Ipv4Addr,
        port: u16,
        timeout: Duration,
    ) -> Option<OpenPort> {
        ports::check(scope.source, ip, port, timeout).await
    }
}

const LONGEST_TEXT: usize = 120;

/// Makes text from the network safe to store and show.
pub(crate) fn clean(text: &str) -> Option<String> {
    let text: String = text.chars().filter(|c| !c.is_control()).take(LONGEST_TEXT).collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn cleans_untrusted_text() {
        assert_eq!(clean(" a\u{1b}[31m\r\nb ").as_deref(), Some("a[31mb"));
        assert_eq!(clean("\0\n "), None);
        assert_eq!(clean(&"x".repeat(5000)).map(|text| text.len()), Some(120));
    }
}
