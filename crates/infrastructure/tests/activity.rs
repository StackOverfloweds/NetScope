#![allow(clippy::unwrap_used)]

use netscope_application::ports::{
    ActivityRepository, LookupSource, NetworkIdentity, Observed, SourceConfig,
};
use netscope_domain::activity::ActivityCount;
use netscope_infrastructure::{
    activity::SystemLookupSource,
    database::{Database, SqliteActivityRepository},
};

const MINUTE: i64 = 60_000;

fn count(label: &str, minute: i64, requests: u32) -> ActivityCount {
    ActivityCount {
        client: "192.0.2.20".into(),
        device_id: None,
        label: label.into(),
        is_known: true,
        minute: minute * MINUTE,
        last_at: minute * MINUTE + i64::from(requests),
        requests,
        rx_bytes: 100,
        tx_bytes: 7,
    }
}

#[tokio::test]
async fn the_same_minute_adds_up_and_old_ones_disappear() {
    let folder = tempfile::tempdir().unwrap();
    let database = Database::open(&folder.path().join("netscope.db")).await.unwrap();
    let activity = SqliteActivityRepository::new(database.clone());
    let identity = NetworkIdentity {
        interface_id: "eth0".into(),
        cidr: "192.0.2.0/24".into(),
        label: None,
        gateway_ip: Some([192, 0, 2, 1].into()),
        gateway_mac: Some("02:00:00:00:00:01".into()),
    };
    let network = activity.network(&identity).await.unwrap();
    assert_eq!(activity.network(&NetworkIdentity { gateway_mac: None, ..identity }).await.unwrap(), network);

    activity.add(network, &[count("YouTube", 10, 2), count("TikTok", 11, 1)]).await.unwrap();
    sqlx::query(
        "INSERT INTO discovered_devices (id, network_id, identity_key, status, first_seen_at, last_seen_at)
         VALUES (7, ?, 'ip:192.0.2.20', 'online', 1, 1)",
    )
    .bind(network)
    .execute(database.pool())
    .await
    .unwrap();
    sqlx::query("INSERT INTO device_interfaces (device_id, ip, source, last_seen_at) VALUES (7, '192.0.2.20', 'arp', 1)")
        .execute(database.pool())
        .await
        .unwrap();
    activity.add(network, &[count("YouTube", 10, 3)]).await.unwrap();

    let counts = activity.counts(network, 0).await.unwrap();
    let summary: Vec<_> =
        counts.iter().map(|count| (count.label.as_str(), count.requests, count.device_id)).collect();
    assert_eq!(summary, [("YouTube", 5, Some(7)), ("TikTok", 1, None)]);
    assert_eq!((counts[0].rx_bytes, counts[0].tx_bytes), (200, 14));
    assert_eq!(counts[0].last_at, 10 * MINUTE + 3);

    // Too many rows: only the device that sent them loses its oldest ones.
    sqlx::query(
        "WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < 500500)
         INSERT INTO service_activity SELECT ?, (100 + i / 1000) * 60000, '192.0.2.66', 'site' || i, 0, NULL, 1, 1, 0, 0 FROM n",
    )
    .bind(network)
    .execute(database.pool())
    .await
    .unwrap();
    activity.delete_before(0).await.unwrap();
    let left = activity.counts(network, 0).await.unwrap();
    assert!((499_000..=500_000).contains(&left.len()), "{}", left.len());
    assert_eq!(left.iter().filter(|count| count.client == "192.0.2.20").count(), 2);
    activity.delete_before(i64::MAX).await.unwrap();
    activity.add(network, &[count("YouTube", 10, 2), count("TikTok", 11, 1)]).await.unwrap();

    activity.delete_before(11 * MINUTE).await.unwrap();
    assert_eq!(activity.counts(network, 0).await.unwrap().len(), 1);
    activity.delete_before(i64::MAX).await.unwrap();
    assert!(activity.counts(network, 0).await.unwrap().is_empty());
}

#[tokio::test]
async fn the_server_answers_only_its_network_and_closes_again() {
    use tokio::{
        net::UdpSocket,
        time::{Duration, timeout},
    };
    let source = SystemLookupSource {
        capture: std::sync::Arc::new(netscope_platform::SystemCapture),
        dns_port: std::sync::Arc::new(netscope_platform::SystemDnsPort),
    };
    let me = std::net::Ipv4Addr::LOCALHOST;
    let port = UdpSocket::bind((me, 0)).await.unwrap().local_addr().unwrap().port();
    let config = |network: &str| SourceConfig::OwnServer {
        address: me,
        port,
        networks: vec![network.parse().unwrap()],
        // Nobody answers there, so the server has to say that it failed.
        upstreams: vec!["127.0.0.254".parse().unwrap()],
    };
    let request =
        b"\x12\x34\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x03www\x07example\x03com\x00\x00\x01\x00\x01";
    let client = UdpSocket::bind((me, 0)).await.unwrap();
    let mut buffer = [0; 512];

    let mut lookups = source.open(config("127.0.0.0/8")).await.unwrap();
    client.send_to(request, (me, port)).await.unwrap();
    let Observed::Lookups(found) = lookups.recv().await.unwrap().unwrap() else { panic!("no lookup") };
    assert_eq!((found[0].name.as_str(), found[0].client), ("www.example.com", me.into()));
    let (length, _) = timeout(Duration::from_secs(5), client.recv_from(&mut buffer)).await.unwrap().unwrap();
    assert_eq!((length, &buffer[..4]), (12, &[0x12, 0x34, 0x81, 0x82][..]));
    assert!(source.open(config("127.0.0.0/8")).await.is_err());

    drop(lookups);
    let mut reopened = Err(());
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(20)).await;
        reopened = source.open(config("192.0.2.0/24")).await.map_err(drop);
        if reopened.is_ok() {
            break;
        }
    }
    let mut lookups = reopened.unwrap();
    client.send_to(request, (me, port)).await.unwrap();
    assert!(timeout(Duration::from_millis(300), lookups.recv()).await.is_err());
}
