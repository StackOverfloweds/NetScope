use std::sync::{Mutex, PoisonError};

use netscope_domain::network::{NetworkInterface, NetworkSnapshot, NetworkState};

use crate::{
    AppResult,
    ports::{InterfaceRepository, NetworkProbe},
};

pub struct NetworkService<P, R> {
    probe: P,
    repository: R,
    saved: Mutex<Option<Vec<NetworkInterface>>>,
}

impl<P: NetworkProbe, R: InterfaceRepository> NetworkService<P, R> {
    pub fn new(probe: P, repository: R) -> Self {
        Self { probe, repository, saved: Mutex::new(None) }
    }

    /// Reads the current state and records the interfaces when they changed.
    pub async fn snapshot(&self, preferred: Option<&str>) -> AppResult<NetworkSnapshot> {
        let state: NetworkState = self.probe.read().await?.with_gateways_from_routes();
        self.record(&state.interfaces).await?;
        Ok(NetworkSnapshot::new(state, preferred))
    }

    async fn record(&self, interfaces: &[NetworkInterface]) -> AppResult<()> {
        // Signal strength changes constantly and is not stored.
        let current: Vec<_> =
            interfaces.iter().cloned().map(|i| NetworkInterface { wifi: None, ..i }).collect();
        if self.saved.lock().unwrap_or_else(PoisonError::into_inner).as_ref() == Some(&current) {
            return Ok(());
        }
        self.repository.save(&current).await?;
        *self.saved.lock().unwrap_or_else(PoisonError::into_inner) = Some(current);
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use netscope_domain::network::{DhcpStatus, InterfaceKind, LinkStatus, WifiInfo};

    use super::*;

    #[derive(Default)]
    struct Probe {
        interfaces: Mutex<Vec<NetworkInterface>>,
    }

    impl NetworkProbe for &Probe {
        async fn read(&self) -> AppResult<NetworkState> {
            Ok(NetworkState { interfaces: self.interfaces.lock().unwrap().clone(), ..Default::default() })
        }
    }

    #[derive(Default)]
    struct Repository {
        saves: AtomicUsize,
    }

    impl InterfaceRepository for &Repository {
        async fn save(&self, _: &[NetworkInterface]) -> AppResult<()> {
            self.saves.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
    }

    fn wifi(signal: u8, status: LinkStatus) -> NetworkInterface {
        NetworkInterface {
            id: "wlan0".into(),
            index: 1,
            name: "wlan0".into(),
            description: None,
            kind: InterfaceKind::Wifi,
            status,
            mac: None,
            ipv4: vec![],
            ipv6: vec![],
            gateways: vec![],
            dns_servers: vec![],
            dhcp: DhcpStatus::Unknown,
            mtu: None,
            wifi: Some(WifiInfo {
                ssid: None,
                bssid: None,
                signal_percent: Some(signal),
                frequency_mhz: None,
            }),
        }
    }

    #[tokio::test]
    async fn saves_only_when_something_other_than_the_signal_changed() {
        let (probe, repository) = (Probe::default(), Repository::default());
        let service = NetworkService::new(&probe, &repository);
        for (interface, expected_saves) in
            [(wifi(70, LinkStatus::Up), 1), (wifi(40, LinkStatus::Up), 1), (wifi(40, LinkStatus::NoLink), 2)]
        {
            *probe.interfaces.lock().unwrap() = vec![interface.clone()];
            let snapshot = service.snapshot(None).await.unwrap();
            assert_eq!(snapshot.interfaces, [interface]);
            assert_eq!(repository.saves.load(Ordering::Relaxed), expected_saves);
        }
    }
}
