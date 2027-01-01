use std::fs;

use netscope_application::ports::Counters;
use netscope_domain::network::NetworkInterface;

pub fn counters(interface: &NetworkInterface) -> Option<Counters> {
    let read = |name: &str| {
        let path = format!("/sys/class/net/{}/statistics/{name}", interface.name);
        fs::read_to_string(path).ok()?.trim().parse().ok()
    };
    Some(Counters { received: read("rx_bytes")?, sent: read("tx_bytes")? })
}
