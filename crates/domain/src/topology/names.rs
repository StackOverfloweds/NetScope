//! Names for devices that have none, from their role and place in the network.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    net::Ipv4Addr,
};

use super::TopologyNode;
use crate::device::DeviceCategory;

/// What the way to the Internet says about the routers on it.
#[derive(Default)]
pub struct RouterPlaces {
    /// Node id to the place, counted from the Internet. The first place is 1.
    pub places: HashMap<String, usize>,
    /// The first router is proven to connect to the provider.
    pub has_main: bool,
}

fn role(category: DeviceCategory) -> Option<&'static str> {
    Some(match category {
        DeviceCategory::Gateway | DeviceCategory::Router => "Router",
        DeviceCategory::Switch => "Switch",
        DeviceCategory::AccessPoint => "Access point",
        DeviceCategory::Server => "Server",
        DeviceCategory::Desktop => "Desktop",
        DeviceCategory::Laptop => "Laptop",
        DeviceCategory::Smartphone => "Smartphone",
        DeviceCategory::Printer => "Printer",
        DeviceCategory::Iot => "IoT device",
        DeviceCategory::Camera => "Camera",
        DeviceCategory::Unknown => return None,
    })
}

/// Only an address as label means that no name is known. A device without a known role keeps it, and so
/// do `aliases`: they are other addresses of a router that is already on the map.
pub fn name_by_role(
    nodes: &mut BTreeMap<String, TopologyNode>,
    path: &RouterPlaces,
    aliases: &HashSet<String>,
) {
    let role_of = |node: &TopologyNode| {
        if path.places.contains_key(&node.id) { Some("Router") } else { role(node.category) }
    };
    let routers =
        nodes.values().filter(|node| role_of(node) == Some("Router") && !aliases.contains(&node.id)).count();
    let mut unnamed: Vec<&mut TopologyNode> = nodes
        .values_mut()
        .filter(|node| node.label.parse::<Ipv4Addr>().is_ok() && !aliases.contains(&node.id))
        .collect();
    // In the order of discovery, so that a new device does not change the numbers of the others.
    unnamed.sort_by_key(|node| node.device.as_ref().map_or(i64::MAX, |device| device.id));
    let mut totals: HashMap<&str, usize> = HashMap::new();
    for node in &unnamed {
        if let Some(role) = role_of(node) {
            *totals.entry(role).or_default() += 1;
        }
    }
    // Routers beside the way to the Internet continue after those on it.
    let mut used = HashMap::from([("Router", path.places.values().copied().max().unwrap_or(0))]);
    for node in unnamed {
        if node.device.as_ref().is_some_and(|device| device.is_this_computer) {
            node.label = "This computer".into();
            continue;
        }
        let Some(role) = role_of(node) else { continue };
        let place = path.places.get(&node.id).copied();
        let number = place.unwrap_or_else(|| {
            let last = used.entry(role).or_default();
            *last += 1;
            *last
        });
        let is_only = if role == "Router" { routers == 1 } else { totals[role] == 1 };
        node.label = match place {
            Some(1) if path.has_main => "Main router".into(),
            _ if is_only => role.into(),
            _ => format!("{role} {number}"),
        };
    }
}
