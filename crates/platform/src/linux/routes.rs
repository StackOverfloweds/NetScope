use std::{
    collections::HashSet,
    error::Error,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use futures_util::TryStreamExt;
use ipnet::IpNet;
use netlink_packet_route::{
    AddressFamily,
    route::{RouteAddress, RouteAttribute, RouteFlags, RouteMessage, RouteProtocol, RouteType},
};
use netscope_domain::network::Route;
use rtnetlink::RouteMessageBuilder;

const LOCAL_TABLE: u32 = 255;

/// Returns the unicast routes, and the interfaces that got a route from a DHCP client.
pub async fn read() -> Result<(Vec<Route>, HashSet<u32>), Box<dyn Error + Send + Sync>> {
    let (connection, handle, _) = rtnetlink::new_connection()?;
    let connection = tokio::spawn(connection);
    let mut messages = vec![];
    for request in
        [RouteMessageBuilder::<Ipv4Addr>::new().build(), RouteMessageBuilder::<Ipv6Addr>::new().build()]
    {
        messages.extend(handle.route().get(request).execute().try_collect::<Vec<_>>().await?);
    }
    connection.abort();

    let dhcp = messages
        .iter()
        .filter(|message| message.header.protocol == RouteProtocol::Dhcp)
        .flat_map(|message| parse(message).into_iter().map(|route| route.interface_index))
        .collect();
    Ok((messages.iter().flat_map(parse).collect(), dhcp))
}

/// One message becomes several routes when it has several next hops.
fn parse(message: &RouteMessage) -> Vec<Route> {
    let header = &message.header;
    if header.kind != RouteType::Unicast || header.flags.contains(RouteFlags::Cloned) {
        return vec![];
    }
    let mut destination = match header.address_family {
        AddressFamily::Inet => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        AddressFamily::Inet6 => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
        _ => return vec![],
    };
    let (mut table, mut metric) = (u32::from(header.table), 0);
    let mut single_hop = (None, None);
    let mut hops = vec![];
    for attribute in &message.attributes {
        match attribute {
            RouteAttribute::Destination(address) => destination = ip(address).unwrap_or(destination),
            RouteAttribute::Gateway(address) => single_hop.1 = ip(address),
            RouteAttribute::Oif(index) => single_hop.0 = Some(*index),
            RouteAttribute::Priority(value) => metric = *value,
            RouteAttribute::Table(value) => table = *value,
            RouteAttribute::MultiPath(next_hops) => hops.extend(next_hops.iter().map(|hop| {
                let gateway = hop.attributes.iter().find_map(|attribute| match attribute {
                    RouteAttribute::Gateway(address) => ip(address),
                    _ => None,
                });
                (hop.interface_index, gateway)
            })),
            _ => {}
        }
    }
    if table == LOCAL_TABLE {
        return vec![];
    }
    if let (Some(index), gateway) = single_hop {
        hops.push((index, gateway));
    }
    let Ok(destination) = IpNet::new(destination, header.destination_prefix_length) else {
        return vec![];
    };
    hops.into_iter()
        .map(|(interface_index, gateway)| Route {
            destination: destination.to_string(),
            gateway,
            interface_index,
            interface_name: None,
            metric,
            table: Some(table),
        })
        .collect()
}

fn ip(address: &RouteAddress) -> Option<IpAddr> {
    match address {
        RouteAddress::Inet(address) => Some((*address).into()),
        RouteAddress::Inet6(address) => Some((*address).into()),
        _ => None,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use netlink_packet_route::route::RouteNextHop;

    use super::*;

    fn message(attributes: Vec<RouteAttribute>) -> RouteMessage {
        let mut message = RouteMessage::default();
        message.header.address_family = AddressFamily::Inet;
        message.header.kind = RouteType::Unicast;
        message.header.table = 254;
        message.attributes = attributes;
        message
    }

    fn gateway(last: u8) -> RouteAttribute {
        RouteAttribute::Gateway(RouteAddress::Inet(Ipv4Addr::new(192, 0, 2, last)))
    }

    #[test]
    fn reads_a_default_route() {
        let routes = parse(&message(vec![gateway(1), RouteAttribute::Oif(3), RouteAttribute::Priority(600)]));
        assert_eq!(routes.len(), 1);
        assert!(routes[0].is_default());
        assert_eq!(routes[0].gateway.unwrap().to_string(), "192.0.2.1");
        assert_eq!((routes[0].interface_index, routes[0].metric, routes[0].table), (3, 600, Some(254)));
    }

    #[test]
    fn splits_a_multipath_route() {
        let hop = |index, last| {
            let mut hop = RouteNextHop::default();
            hop.interface_index = index;
            hop.attributes = vec![gateway(last)];
            hop
        };
        let routes = parse(&message(vec![RouteAttribute::MultiPath(vec![hop(2, 1), hop(3, 2)])]));
        let indexes: Vec<u32> = routes.iter().map(|route| route.interface_index).collect();
        assert_eq!(indexes, [2, 3]);
    }

    #[test]
    fn ignores_the_local_table_and_non_unicast_routes() {
        assert!(parse(&message(vec![RouteAttribute::Oif(1), RouteAttribute::Table(255)])).is_empty());
        let mut blackhole = message(vec![RouteAttribute::Oif(1)]);
        blackhole.header.kind = RouteType::BlackHole;
        assert!(parse(&blackhole).is_empty());
    }
}
