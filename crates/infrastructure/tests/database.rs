#![allow(clippy::unwrap_used)]

use netscope_application::{ErrorCode, ports::SettingsRepository};
use netscope_domain::settings::{AppSettings, Theme};
use netscope_infrastructure::database::{Database, SqliteSettingsRepository};

const REQUIRED_TABLES: [&str; 12] = [
    "network_interfaces",
    "scan_sessions",
    "discovered_devices",
    "device_interfaces",
    "device_ports",
    "topology_nodes",
    "topology_edges",
    "monitoring_sessions",
    "monitoring_metrics",
    "device_events",
    "scan_configurations",
    "application_settings",
];

#[tokio::test]
async fn creates_every_required_table_in_a_new_database() {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(&dir.path().join("nested/netscope.db")).await.unwrap();
    for table in REQUIRED_TABLES {
        let found: i64 =
            sqlx::query_scalar("SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?")
                .bind(table)
                .fetch_one(db.pool())
                .await
                .unwrap();
        assert_eq!(found, 1, "missing table {table}");
    }
}

#[tokio::test]
async fn settings_survive_reopening_the_database() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("netscope.db");
    let dark = AppSettings { theme: Theme::Dark };

    let db = Database::open(&path).await.unwrap();
    let repository = SqliteSettingsRepository::new(db.clone());
    assert_eq!(repository.load().await.unwrap(), None);
    repository.save(&AppSettings::default()).await.unwrap();
    repository.save(&dark).await.unwrap();
    db.close().await;

    let reopened = SqliteSettingsRepository::new(Database::open(&path).await.unwrap());
    assert_eq!(reopened.load().await.unwrap(), Some(dark));
}

#[tokio::test]
async fn unreadable_settings_fall_back_to_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(&dir.path().join("netscope.db")).await.unwrap();
    sqlx::query("INSERT INTO application_settings VALUES ('app_settings', '{\"theme\":\"neon\"}', 1)")
        .execute(db.pool())
        .await
        .unwrap();
    assert_eq!(SqliteSettingsRepository::new(db).load().await.unwrap(), None);
}

#[tokio::test]
async fn foreign_keys_are_enforced() {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(&dir.path().join("netscope.db")).await.unwrap();
    let orphan = sqlx::query(
        "INSERT INTO device_ports (device_id, protocol, port, state, last_seen_at) VALUES (99, 'tcp', 80, 'open', 1)",
    )
    .execute(db.pool())
    .await;
    assert!(orphan.is_err());
}

#[tokio::test]
async fn a_file_that_is_not_a_database_is_reported_and_left_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("netscope.db");
    let content = "not a database ".repeat(100);
    std::fs::write(&path, &content).unwrap();
    let error = Database::open(&path).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::DatabaseUnavailable);
    assert!(error.remediation.is_some());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
}
