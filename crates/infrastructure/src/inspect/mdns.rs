use std::{collections::HashSet, net::Ipv4Addr, time::Duration};

use mdns_sd::{IfKind, ResolvedService, ServiceDaemon, ServiceEvent, instance_name_unescaped};
use netscope_application::ports::Announcement;
use netscope_domain::device::{DeviceService, ServiceSource};
use tokio::{
    sync::mpsc::{UnboundedSender, unbounded_channel},
    task::JoinSet,
    time::{Instant, timeout_at},
};

use super::clean;

/// Answers with the service types that exist on the network.
const ALL_TYPES: &str = "_services._dns-sd._udp.local.";
/// A device may announce any number of made-up types.
const MOST_TYPES: usize = 100;

struct Daemon(ServiceDaemon);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.shutdown();
    }
}

pub async fn listen(source: Ipv4Addr, duration: Duration) -> mdns_sd::Result<Vec<Announcement>> {
    let deadline = Instant::now() + duration;
    let daemon = Daemon(ServiceDaemon::new()?);
    daemon.0.disable_interface(IfKind::All)?;
    daemon.0.enable_interface(IfKind::Addr(source.into()))?;

    let (events, mut received) = unbounded_channel();
    let mut browsers = JoinSet::new(); // stops every browser when dropped
    browse(&daemon, ALL_TYPES, &events, &mut browsers)?;
    let mut types = HashSet::new();
    let mut found = vec![];
    while let Ok(Some(event)) = timeout_at(deadline, received.recv()).await {
        match event {
            ServiceEvent::ServiceFound(ty, service_type) if ty == ALL_TYPES => {
                if types.len() < MOST_TYPES && types.insert(service_type.clone()) {
                    // Invalid type names are refused here, which is fine to ignore.
                    let _ = browse(&daemon, &service_type, &events, &mut browsers);
                }
            }
            ServiceEvent::ServiceResolved(service) => found.extend(announcements(&service)),
            _ => {}
        }
    }
    Ok(found)
}

fn browse(
    daemon: &Daemon,
    service_type: &str,
    events: &UnboundedSender<ServiceEvent>,
    browsers: &mut JoinSet<()>,
) -> mdns_sd::Result<()> {
    let receiver = daemon.0.browse(service_type)?;
    let events = events.clone();
    browsers.spawn(async move {
        while let Ok(event) = receiver.recv_async().await {
            if events.send(event).is_err() {
                break;
            }
        }
    });
    Ok(())
}

fn announcements(service: &ResolvedService) -> Vec<Announcement> {
    let Some(kind) = clean(service.ty_domain.trim_end_matches('.').trim_end_matches(".local")) else {
        return vec![];
    };
    let hostname = clean(service.host.trim_end_matches('.').trim_end_matches(".local"));
    let name = clean(&instance_name_unescaped(&service.fullname));
    service
        .get_addresses_v4()
        .into_iter()
        .map(|ip| Announcement {
            ip,
            hostname: hostname.clone(),
            service: DeviceService { source: ServiceSource::Mdns, kind: kind.clone(), name: name.clone() },
        })
        .collect()
}
