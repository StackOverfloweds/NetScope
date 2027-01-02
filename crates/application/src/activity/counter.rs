//! Adds up lookups. Every limit is per device, so a device that floods the server cannot hide what
//! the others do, and nothing it does goes uncounted.

use std::{
    collections::{HashMap, HashSet},
    net::IpAddr,
};

use netscope_domain::activity::{ActivityCount, MINUTE_MS, recognize};

use crate::ports::{Lookup, Traffic};

/// Devices ask for IPv4, IPv6 and more at the same time. That is one request here.
const SAME_REQUEST_MS: i64 = 2_000;
const MOST_RECENT: usize = 1_000;
/// Far more than a person opens in a minute.
pub const MOST_LABELS: usize = 200;
/// More than a home or an office has. Protects against invented senders.
const MOST_CLIENTS: usize = 4_096;
pub const OTHER: &str = "Other sites";

#[derive(Default)]
struct Client {
    recent: HashMap<String, i64>,
    minute: i64,
    /// Unknown sites of this minute.
    labels: HashSet<String>,
}

#[derive(Default)]
pub struct Counter {
    clients: HashMap<IpAddr, Client>,
    pending: HashMap<(IpAddr, String, i64), ActivityCount>,
    /// A limit was reached.
    pub is_flooded: bool,
}

impl Counter {
    pub fn add(&mut self, lookup: Lookup) {
        let Lookup { at, client, name } = lookup;
        let Some(label) = recognize(&name) else { return };
        let Some(client) = self.client(client) else { return };
        let name = name.to_ascii_lowercase();
        if client.recent.get(&name).is_some_and(|before| (at - before).abs() < SAME_REQUEST_MS) {
            return;
        }
        if client.recent.len() < MOST_RECENT {
            client.recent.insert(name, at);
        }
        self.count(Traffic { at, client: lookup.client, label, connections: 1, rx_bytes: 0, tx_bytes: 0 });
    }

    /// `None` when there are too many.
    fn client(&mut self, address: IpAddr) -> Option<&mut Client> {
        let address = address.to_canonical();
        if self.clients.len() >= MOST_CLIENTS && !self.clients.contains_key(&address) {
            self.is_flooded = true;
            return None;
        }
        Some(self.clients.entry(address).or_default())
    }

    pub fn count(&mut self, traffic: Traffic) {
        let Traffic { at, client: address, label: mut found, connections, rx_bytes, tx_bytes } = traffic;
        let Some(client) = self.client(address) else { return };
        let address = address.to_canonical();
        let minute = at.div_euclid(MINUTE_MS) * MINUTE_MS;
        if minute > client.minute {
            client.minute = minute;
            client.labels.clear();
        }
        // Services come from a fixed list, so only unknown sites can become too many.
        if !found.is_known && !client.labels.contains(&found.label) {
            if client.labels.len() < MOST_LABELS {
                client.labels.insert(found.label.clone());
            } else {
                self.is_flooded = true;
                OTHER.clone_into(&mut found.label);
            }
        }
        let entry =
            self.pending.entry((address, found.label.clone(), minute)).or_insert_with(|| ActivityCount {
                client: address.to_string(),
                device_id: None,
                label: found.label,
                is_known: found.is_known,
                minute,
                last_at: at,
                requests: 0,
                rx_bytes: 0,
                tx_bytes: 0,
            });
        entry.requests = entry.requests.saturating_add(connections);
        entry.rx_bytes = entry.rx_bytes.saturating_add(rx_bytes);
        entry.tx_bytes = entry.tx_bytes.saturating_add(tx_bytes);
        entry.last_at = entry.last_at.max(at);
    }

    /// What was added since the last time.
    pub fn take(&mut self, now: i64) -> Vec<ActivityCount> {
        self.clients.retain(|_, client| {
            client.recent.retain(|_, at| now - *at < SAME_REQUEST_MS);
            // Its labels matter until the minute is over.
            !client.recent.is_empty() || now - client.minute < 2 * MINUTE_MS
        });
        std::mem::take(&mut self.pending).into_values().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    fn lookup(client: [u8; 4], name: String, at: i64) -> Lookup {
        Lookup { at, client: client.into(), name }
    }

    #[test]
    fn a_flood_hides_nothing() {
        let mut counter = Counter::default();
        for round in 0..3 {
            for number in 0..5_000 {
                counter.add(lookup([192, 0, 2, 66], format!("site{round}x{number}.com"), NOW));
            }
            counter.add(lookup([192, 0, 2, 66], format!("v{round}.youtube.com"), NOW));
            counter.add(lookup([192, 0, 2, 20], format!("v{round}.tiktok.com"), NOW));
            let counts = counter.take(NOW);
            let of = |client: &str| -> u32 {
                counts.iter().filter(|count| count.client == client).map(|count| count.requests).sum()
            };
            assert_eq!((of("192.0.2.66"), of("192.0.2.20")), (5_001, 1));
            assert!(counts.iter().any(|count| count.label == "YouTube"));
            // The limit holds for the whole minute, and not again after every save.
            assert!(counts.len() <= if round == 0 { MOST_LABELS + 3 } else { 3 });
        }
        assert!(counter.is_flooded);
        counter.add(lookup([192, 0, 2, 66], "late.com".into(), NOW + MINUTE_MS));
        assert_eq!(counter.take(NOW + MINUTE_MS)[0].label, "late.com");
    }

    #[test]
    fn devices_that_are_gone_are_forgotten() {
        let mut counter = Counter::default();
        counter.add(lookup([192, 0, 2, 20], "www.example.com".into(), NOW));
        counter.take(NOW + 3 * MINUTE_MS);
        assert!(counter.clients.is_empty());
    }
}
