#![allow(clippy::unwrap_used)]

use std::time::{SystemTime, UNIX_EPOCH};

use netscope_application::ports::{DeviceRepository, Metric, MonitorRepository, NetworkIdentity, NewSample};
use netscope_domain::{
    device::DeviceStatus,
    monitoring::{HistoryRange, MonitorEvent, TargetKind},
};
use netscope_infrastructure::database::{Database, SqliteDeviceRepository, SqliteMonitorRepository};

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

fn now() -> i64 {
    i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis()).unwrap()
}

fn network(gateway_mac: Option<&str>) -> NetworkIdentity {
    NetworkIdentity {
        interface_id: "eth0".into(),
        cidr: "192.0.2.0/24".into(),
        label: None,
        gateway_ip: Some([192, 0, 2, 1].into()),
        gateway_mac: gateway_mac.map(Into::into),
    }
}

struct Lab {
    database: Database,
    monitor: SqliteMonitorRepository,
    _folder: tempfile::TempDir,
}

async fn lab() -> Lab {
    let folder = tempfile::tempdir().unwrap();
    let database = Database::open(&folder.path().join("netscope.db")).await.unwrap();
    Lab { monitor: SqliteMonitorRepository::new(database.clone()), database, _folder: folder }
}

impl Lab {
    async fn count(&self, resolution: i64) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM monitoring_metrics WHERE resolution_sec = ?")
            .bind(resolution)
            .fetch_one(self.database.pool())
            .await
            .unwrap()
    }
}

fn latency(target_id: i64, value: Option<f64>) -> NewSample {
    NewSample { target_id, metric: Metric::Latency, value }
}

#[tokio::test]
async fn charts_agree_at_every_resolution() {
    let lab = lab().await;
    let (session, network_id) =
        lab.monitor.begin_session(&network(Some("02:00:00:00:00:01")), 5000).await.unwrap();
    let target = lab.monitor.add_target(session, TargetKind::Gateway, None, "192.0.2.1").await.unwrap();
    let link = lab.monitor.add_target(session, TargetKind::Interface, None, "eth0").await.unwrap();
    // Whole half hours fill every step of every chart, so each point has the same weight.
    let start = (now() / (30 * MINUTE) - 1) * 30 * MINUTE;
    for step in 0..360 {
        // One of four pings gets lost, and the others take 10 or 20 ms.
        let value = [Some(10_000.0), Some(20_000.0), None, Some(20_000.0)][step % 4];
        let traffic = NewSample { target_id: link, metric: Metric::Received, value: Some(8000.0) };
        let at = start + step as i64 * 5000;
        lab.monitor.record(network_id, at, &[latency(target, value), traffic], &[]).await.unwrap();
    }
    lab.monitor.maintain(now(), 365, true).await.unwrap();
    lab.monitor.maintain(now(), 365, false).await.unwrap();

    for range in [HistoryRange::Hour, HistoryRange::Day, HistoryRange::Week, HistoryRange::Year] {
        let history = lab.monitor.history(network_id, TargetKind::Gateway, None, range).await.unwrap();
        assert!(!history.points.is_empty() && history.points.len() <= 242, "{range:?}");
        let count = history.points.len() as f64;
        let latency: f64 = history.points.iter().filter_map(|point| point.latency_us).sum();
        let loss: f64 = history.points.iter().filter_map(|point| point.loss_percent).sum();
        assert!((latency / count - 50_000.0 / 3.0).abs() < 300.0, "{range:?}");
        assert!((loss / count - 25.0).abs() < 1.0, "{range:?}");
        assert!(history.points.iter().any(|point| point.max_latency_us == Some(20_000.0)));
        let traffic = lab.monitor.history(network_id, TargetKind::Interface, None, range).await.unwrap();
        assert!(traffic.points.iter().all(|point| (point.rx_bps.unwrap() - 8000.0).abs() < 0.01));
    }
}

#[tokio::test]
async fn old_history_shrinks_and_then_disappears() {
    let lab = lab().await;
    let (session, network_id) = lab.monitor.begin_session(&network(None), 5000).await.unwrap();
    let target = lab.monitor.add_target(session, TargetKind::Gateway, None, "192.0.2.1").await.unwrap();
    let start = now() - 400 * DAY;
    // The app runs for ten days, with a check every ten minutes.
    for minute in (0..10 * 24 * 60).step_by(10) {
        let at = start + minute * MINUTE;
        lab.monitor.record(network_id, at, &[latency(target, Some(5000.0))], &[]).await.unwrap();
        lab.monitor.maintain(at, 365, false).await.unwrap();
    }
    assert!(lab.count(0).await <= 25 * 6 + 1);
    assert!(lab.count(60).await <= 2 * (8 * 24 * 6 + 1));
    assert!((480..=482).contains(&lab.count(3600).await));
    lab.monitor.end_sessions().await.unwrap();
    lab.monitor.maintain(now(), 365, true).await.unwrap();
    assert_eq!((lab.count(0).await, lab.count(60).await, lab.count(3600).await), (0, 0, 0));
}

#[tokio::test]
async fn devices_follow_what_monitoring_sees() {
    let lab = lab().await;
    let (session, network_id) = lab.monitor.begin_session(&network(None), 5000).await.unwrap();
    for query in [
        "INSERT INTO discovered_devices (id, network_id, identity_key, status, first_seen_at, last_seen_at)
         VALUES (7, 1, 'ip:192.0.2.30', 'online', 1, 1)",
        "INSERT INTO device_interfaces (device_id, ip, source, last_seen_at) VALUES (7, '192.0.2.30', 'arp', 1)",
    ] {
        sqlx::query(query).execute(lab.database.pool()).await.unwrap();
    }
    lab.monitor.set_monitored(7, true).await.unwrap();
    lab.monitor.set_monitored(7, true).await.unwrap();
    assert_eq!(lab.monitor.monitored(network_id).await.unwrap(), [(7, [192, 0, 2, 30].into())]);

    let target = lab.monitor.add_target(session, TargetKind::Device, Some(7), "192.0.2.30").await.unwrap();
    let gone = MonitorEvent {
        is_recovery: false,
        target: TargetKind::Device,
        device_id: Some(7),
        address: "192.0.2.30".into(),
        occurred_at: 1000,
        lasted_ms: None,
    };
    lab.monitor
        .record(network_id, 1000, &[latency(target, None)], std::slice::from_ref(&gone))
        .await
        .unwrap();
    let devices = SqliteDeviceRepository::new(lab.database.clone());
    let status = async || devices.device(7).await.unwrap().device;
    assert_eq!(status().await.status, DeviceStatus::Offline);

    // Back after the app was closed for a while, so nobody saw the moment.
    lab.monitor.record(network_id, 9000, &[latency(target, Some(3000.0))], &[]).await.unwrap();
    let device = status().await;
    assert_eq!(
        (device.status, device.last_rtt_us, device.last_seen_at),
        (DeviceStatus::Online, Some(3000), 9000)
    );
    let events = lab.monitor.events(network_id).await.unwrap();
    assert_eq!((events.len(), events[0].is_recovery, &events[1]), (2, true, &gone));
    assert_eq!(devices.device(7).await.unwrap().events.len(), 2);

    // The first ping after an outage can get lost, although the device is back.
    lab.monitor.record(network_id, 10_000, &[], std::slice::from_ref(&gone)).await.unwrap();
    let back = MonitorEvent { is_recovery: true, ..gone.clone() };
    lab.monitor.record(network_id, 11_000, &[latency(target, None)], &[back]).await.unwrap();
    lab.monitor.record(network_id, 12_000, &[latency(target, Some(1.0))], &[]).await.unwrap();
    assert_eq!(lab.monitor.events(network_id).await.unwrap().len(), 4);

    lab.monitor.set_monitored(7, false).await.unwrap();
    assert!(lab.monitor.monitored(network_id).await.unwrap().is_empty());
}

#[tokio::test]
async fn finds_the_network_again_without_its_gateway() {
    let lab = lab().await;
    let (_, first) = lab.monitor.begin_session(&network(Some("02:00:00:00:00:01")), 5000).await.unwrap();
    lab.monitor.recover().await.unwrap();
    let (_, second) = lab.monitor.begin_session(&network(None), 5000).await.unwrap();
    assert_eq!(first, second);
    let (_, other) = lab.monitor.begin_session(&network(Some("02:00:00:00:00:02")), 5000).await.unwrap();
    assert_ne!(first, other);
}
