#![allow(clippy::unwrap_used)]

use std::net::Ipv4Addr;

use netscope_application::ports::{
    DeviceRepository, NewScan, ScanOutcome, ScanRepository, TopologyRepository,
};
use netscope_domain::{
    device::{DeviceCategory, HostObservation},
    scan::{ScanProfile, ScanStatus},
    topology::{ConnectionType, Fact, Position, TopologyInput, TopologyMap, build},
};
use netscope_infrastructure::database::{
    Database, SqliteDeviceRepository, SqliteScanRepository, SqliteTopologyRepository,
};

struct Lab {
    topology: SqliteTopologyRepository,
    devices: SqliteDeviceRepository,
    network: i64,
    _folder: tempfile::TempDir,
}

impl Lab {
    /// A scanned network with a gateway (.1) and two devices.
    async fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let database = Database::open(&folder.path().join("netscope.db")).await.unwrap();
        let scans = SqliteScanRepository::new(database.clone());
        let scan = scans
            .begin(NewScan {
                interface_id: "eth0".into(),
                network_cidr: "192.168.1.0/24".into(),
                network_label: None,
                gateway_ip: Some(ip(1)),
                gateway_mac: Some("m1".into()),
                target: "192.168.1.0/24".into(),
                config: ScanProfile::builtin()[1].config.clone(),
                hosts_total: 254,
            })
            .await
            .unwrap();
        let hosts = (1..=3)
            .map(|last| HostObservation { mac: Some(format!("m{last}")), ..HostObservation::new(ip(last)) })
            .collect();
        let outcome = ScanOutcome {
            status: ScanStatus::Completed,
            hosts_probed: 254,
            hosts,
            covered: vec![],
            error: None,
        };
        scans.finish(scan.id, outcome).await.unwrap();
        Self {
            topology: SqliteTopologyRepository::new(database.clone()),
            devices: SqliteDeviceRepository::new(database),
            network: scan.network_id,
            _folder: folder,
        }
    }

    async fn map(&self) -> TopologyMap {
        let mut map = build(TopologyInput {
            network: Some("192.168.1.0/24".parse().unwrap()),
            gateway: Some(ip(1)),
            gateway_seen_at: 0,
            devices: self.devices.devices(self.network).await.unwrap(),
            observations: self.topology.observations(self.network).await.unwrap(),
            now: 0,
            stale_after_ms: 1,
        });
        self.topology.sync(self.network, &mut map).await.unwrap();
        map
    }
}

fn ip(last: u8) -> Ipv4Addr {
    Ipv4Addr::new(192, 168, 1, last)
}

#[tokio::test]
async fn a_source_replaces_only_its_own_facts() {
    let lab = Lab::new().await;
    let trace = |last| [Fact::Trace { hops: vec![Some(ip(last))] }];
    lab.topology.replace_facts(lab.network, "trace", &trace(1)).await.unwrap();
    lab.topology.set_link(lab.network, 2, 3, Some(ConnectionType::Ethernet)).await.unwrap();
    lab.topology.replace_facts(lab.network, "trace", &trace(2)).await.unwrap();
    let facts: Vec<_> =
        lab.topology.observations(lab.network).await.unwrap().into_iter().map(|item| item.fact).collect();
    assert_eq!(facts.len(), 2);
    assert!(facts.contains(&trace(2)[0]));
    lab.topology.set_link(lab.network, 2, 3, None).await.unwrap();
    assert_eq!(lab.topology.observations(lab.network).await.unwrap().len(), 1);
}

#[tokio::test]
async fn remembers_positions_and_since_when_a_link_is_known() {
    let lab = Lab::new().await;
    let first = lab.map().await;
    let place = Position { x: 10.5, y: -4.0 };
    lab.topology.place(lab.network, Some("device:1"), Some(place)).await.unwrap();
    let second = lab.map().await;
    let position = |map: &TopologyMap, id: &str| map.nodes.iter().find(|n| n.id == id).unwrap().position;
    assert_eq!(position(&first, "device:1"), None);
    assert_eq!(position(&second, "device:1"), Some(place));
    assert_eq!(position(&second, "internet"), None);
    let since = |map: &TopologyMap| map.edges.iter().map(|edge| edge.first_seen_at).collect::<Vec<_>>();
    assert_eq!(since(&first), since(&second));

    lab.topology.place(lab.network, None, None).await.unwrap();
    assert_eq!(position(&lab.map().await, "device:1"), None);
}

#[tokio::test]
async fn a_stated_role_does_not_hide_the_gateway() {
    let lab = Lab::new().await;
    let id = lab.devices.devices(lab.network).await.unwrap()[1].id;
    lab.topology.identify(id, DeviceCategory::Switch, "Says so").await.unwrap();
    let device = lab.devices.device(id).await.unwrap().device;
    assert_eq!((device.category, device.category_score), (DeviceCategory::Switch, 100));
    assert_eq!(device.category_evidence[0].text, "Says so");
}

#[tokio::test]
async fn profiles_are_assigned_per_device_and_cleaned_up() {
    let lab = Lab::new().await;
    lab.topology.add_snmp_profile("office", "v2c", "ref-1").await.unwrap();
    let id = lab.topology.snmp_profiles().await.unwrap()[0].id;
    lab.topology.assign_snmp_profile(1, Some(id)).await.unwrap();
    assert_eq!(lab.topology.snmp_targets(lab.network).await.unwrap(), [(1, "ref-1".to_owned())]);
    assert_eq!(lab.topology.snmp_profiles().await.unwrap()[0].device_ids, [1]);
    assert_eq!(lab.topology.delete_snmp_profile(id).await.unwrap(), "ref-1");
    assert!(lab.topology.snmp_targets(lab.network).await.unwrap().is_empty());
    assert!(lab.topology.delete_snmp_profile(id).await.is_err());
}
