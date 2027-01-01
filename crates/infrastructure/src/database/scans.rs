use std::{
    collections::{BTreeSet, HashSet},
    net::Ipv4Addr,
};

use netscope_application::{
    AppError, AppResult, ErrorCode,
    ports::{NewScan, ScanDetail, ScanOutcome, ScanRepository},
};
use netscope_domain::{
    device::{DeviceCategory, DeviceEventKind, HostObservation, group_by_identity, is_randomized_mac},
    scan::{CUSTOM_PROFILE, DiscoveryMethod, ScanConfig, ScanProfile, ScanSession, ScanStatus},
};
use sqlx::{FromRow, SqliteConnection};

use super::{
    Database, devices, failure, now_ms,
    text::{from_text, json, to_text},
};

pub struct SqliteScanRepository {
    database: Database,
}

impl SqliteScanRepository {
    pub fn new(database: Database) -> Self {
        Self { database }
    }

    async fn scan(&self, id: i64) -> AppResult<ScanSession> {
        sqlx::query_as::<_, ScanRow>("SELECT * FROM scan_sessions WHERE id = ?")
            .bind(id)
            .fetch_optional(self.database.pool())
            .await
            .map_err(failure)?
            .and_then(ScanRow::into_session)
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "This scan is no longer in the database"))
    }

    async fn device_ids(&self, scan_id: i64) -> AppResult<Vec<i64>> {
        sqlx::query_scalar("SELECT DISTINCT device_id FROM scan_observations WHERE scan_id = ?")
            .bind(scan_id)
            .fetch_all(self.database.pool())
            .await
            .map_err(failure)
    }
}

#[derive(FromRow)]
struct ScanRow {
    id: i64,
    network_id: i64,
    target_cidr: String,
    config_json: String,
    status: String,
    started_at: i64,
    finished_at: Option<i64>,
    hosts_total: u32,
    hosts_probed: u32,
    hosts_found: u32,
    error: Option<String>,
}

impl ScanRow {
    fn into_session(self) -> Option<ScanSession> {
        Some(ScanSession {
            id: self.id,
            network_id: self.network_id,
            target: self.target_cidr,
            config: serde_json::from_str(&self.config_json).ok()?,
            status: from_text(&self.status)?,
            started_at: self.started_at,
            finished_at: self.finished_at,
            hosts_total: self.hosts_total,
            hosts_probed: self.hosts_probed,
            hosts_found: self.hosts_found,
            error: self.error,
        })
    }
}

pub(super) async fn audit(
    connection: &mut SqliteConnection,
    action: &str,
    target: &str,
    now: i64,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO audit_logs (action, target, occurred_at) VALUES (?, ?, ?)")
        .bind(action)
        .bind(target)
        .bind(now)
        .execute(connection)
        .await
        .map(drop)
}

impl ScanRepository for SqliteScanRepository {
    async fn recover(&self) -> AppResult<()> {
        sqlx::query(
            "UPDATE scan_sessions SET status = 'interrupted', finished_at = ? WHERE status = 'running'",
        )
        .bind(now_ms())
        .execute(self.database.pool())
        .await
        .map(drop)
        .map_err(failure)
    }

    async fn begin(&self, scan: NewScan) -> AppResult<ScanSession> {
        let now = now_ms();
        // The same address range exists in countless places; the gateway's MAC tells them apart.
        let fingerprint = match &scan.gateway_mac {
            Some(mac) => format!("{}|{mac}", scan.network_cidr),
            None => format!("{}|{}", scan.network_cidr, scan.interface_id),
        };
        let mut transaction = self.database.pool().begin().await.map_err(failure)?;
        let network_id: i64 = sqlx::query_scalar(
            "INSERT INTO networks (fingerprint, label, cidr, gateway_ip, gateway_mac, first_seen_at, last_seen_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
             ON CONFLICT (fingerprint) DO UPDATE SET
               label = coalesce(excluded.label, label), gateway_ip = excluded.gateway_ip,
               last_seen_at = excluded.last_seen_at
             RETURNING id",
        )
        .bind(fingerprint)
        .bind(&scan.network_label)
        .bind(&scan.network_cidr)
        .bind(scan.gateway_ip.map(|ip| ip.to_string()))
        .bind(&scan.gateway_mac)
        .bind(now)
        .fetch_one(&mut *transaction)
        .await
        .map_err(failure)?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO scan_sessions
               (network_id, interface_id, target_cidr, config_json, status, started_at, hosts_total)
             VALUES (?, (SELECT id FROM network_interfaces WHERE os_key = ?), ?, ?, 'running', ?, ?)
             RETURNING id",
        )
        .bind(network_id)
        .bind(&scan.interface_id)
        .bind(&scan.target)
        .bind(json(&scan.config))
        .bind(now)
        .bind(scan.hosts_total)
        .fetch_one(&mut *transaction)
        .await
        .map_err(failure)?;
        audit(&mut transaction, "scan_started", &scan.target, now).await.map_err(failure)?;
        transaction.commit().await.map_err(failure)?;
        self.scan(id).await
    }

    async fn finish(&self, scan_id: i64, outcome: ScanOutcome) -> AppResult<ScanSession> {
        let scan = self.scan(scan_id).await?;
        let now = now_ms();
        let found = u32::try_from(outcome.hosts.len()).unwrap_or(u32::MAX);
        let mut transaction = self.database.pool().begin().await.map_err(failure)?;
        store(&mut transaction, &scan, outcome.hosts, &outcome.covered, now).await.map_err(failure)?;
        let status = to_text(&outcome.status);
        sqlx::query(
            "UPDATE scan_sessions SET status = ?, finished_at = ?, hosts_probed = ?, hosts_found = ?, error = ?
             WHERE id = ?",
        )
        .bind(&status)
        .bind(now)
        .bind(outcome.hosts_probed)
        .bind(found)
        .bind(&outcome.error)
        .bind(scan_id)
        .execute(&mut *transaction)
        .await
        .map_err(failure)?;
        audit(&mut transaction, &format!("scan_{status}"), &scan.target, now).await.map_err(failure)?;
        transaction.commit().await.map_err(failure)?;
        self.scan(scan_id).await
    }

    async fn scans(&self) -> AppResult<Vec<ScanSession>> {
        let rows: Vec<ScanRow> =
            sqlx::query_as("SELECT * FROM scan_sessions ORDER BY started_at DESC, id DESC LIMIT 200")
                .fetch_all(self.database.pool())
                .await
                .map_err(failure)?;
        Ok(rows.into_iter().filter_map(ScanRow::into_session).collect())
    }

    async fn scan_detail(&self, scan_id: i64) -> AppResult<ScanDetail> {
        let scan = self.scan(scan_id).await?;
        let seen: HashSet<i64> = self.device_ids(scan_id).await?.into_iter().collect();
        // An incomplete scan cannot tell who is missing.
        let compared_with: Option<i64> = if scan.status == ScanStatus::Completed {
            sqlx::query_scalar(
                "SELECT id FROM scan_sessions
                 WHERE network_id = ? AND target_cidr = ? AND status = 'completed' AND id < ?
                 ORDER BY id DESC LIMIT 1",
            )
            .bind(scan.network_id)
            .bind(&scan.target)
            .bind(scan_id)
            .fetch_optional(self.database.pool())
            .await
            .map_err(failure)?
        } else {
            None
        };
        let before: Option<HashSet<i64>> = match compared_with {
            Some(previous) => Some(self.device_ids(previous).await?.into_iter().collect()),
            None => None,
        };
        let all = devices::load(self.database.pool(), scan.network_id).await?;
        let (devices, others): (Vec<_>, Vec<_>) =
            all.into_iter().partition(|device| seen.contains(&device.id));
        let appeared = before.as_ref().map_or_else(Vec::new, |before| {
            devices.iter().map(|device| device.id).filter(|id| !before.contains(id)).collect()
        });
        let disappeared = others
            .into_iter()
            .filter(|device| before.as_ref().is_some_and(|before| before.contains(&device.id)))
            .collect();
        Ok(ScanDetail { scan, devices, compared_with, appeared, disappeared })
    }

    async fn profiles(&self) -> AppResult<Vec<ScanProfile>> {
        let mut profiles = ScanProfile::builtin().to_vec();
        let custom: Option<CustomRow> = sqlx::query_as("SELECT * FROM scan_configurations WHERE name = ?")
            .bind(CUSTOM_PROFILE)
            .fetch_optional(self.database.pool())
            .await
            .map_err(failure)?;
        profiles.extend(custom.and_then(CustomRow::into_profile));
        Ok(profiles)
    }

    async fn save_custom_profile(&self, config: &ScanConfig) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO scan_configurations
               (name, timeout_ms, retry_count, concurrency, rate_limit_pps, methods_json, ports_json, excludes_json)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (name) DO UPDATE SET
               timeout_ms = excluded.timeout_ms, retry_count = excluded.retry_count,
               concurrency = excluded.concurrency, rate_limit_pps = excluded.rate_limit_pps,
               methods_json = excluded.methods_json, ports_json = excluded.ports_json,
               excludes_json = excluded.excludes_json",
        )
        .bind(CUSTOM_PROFILE)
        .bind(config.timeout_ms)
        .bind(config.retry_count)
        .bind(config.concurrency)
        .bind(config.rate_limit_pps)
        .bind(json(&config.methods))
        .bind(json(&config.ports))
        .bind(json(&config.excludes))
        .execute(self.database.pool())
        .await
        .map(drop)
        .map_err(failure)
    }
}

#[derive(FromRow)]
struct CustomRow {
    name: String,
    timeout_ms: u32,
    retry_count: u8,
    concurrency: u16,
    rate_limit_pps: u16,
    methods_json: String,
    ports_json: String,
    excludes_json: String,
}

impl CustomRow {
    fn into_profile(self) -> Option<ScanProfile> {
        Some(ScanProfile {
            name: self.name,
            is_builtin: false,
            config: ScanConfig {
                timeout_ms: self.timeout_ms,
                retry_count: self.retry_count,
                concurrency: self.concurrency,
                rate_limit_pps: self.rate_limit_pps,
                methods: serde_json::from_str(&self.methods_json).ok()?,
                ports: serde_json::from_str(&self.ports_json).ok()?,
                excludes: serde_json::from_str(&self.excludes_json).ok()?,
            },
        })
    }
}

/// Merges what a scan saw into the known devices. Details a scan did not look for are kept.
async fn store(
    db: &mut SqliteConnection,
    scan: &ScanSession,
    hosts: Vec<HostObservation>,
    covered: &[Ipv4Addr],
    now: i64,
) -> sqlx::Result<()> {
    let mut seen = HashSet::new();
    for (key, group) in group_by_identity(hosts) {
        seen.insert(store_device(db, scan, &key, &group, now).await?);
    }

    let covered: HashSet<String> = covered.iter().map(ToString::to_string).collect();
    let online: Vec<(i64, Option<String>)> = sqlx::query_as(
        "SELECT d.id, i.ip FROM discovered_devices d JOIN device_interfaces i ON i.device_id = d.id
         WHERE d.network_id = ? AND d.status <> 'offline'",
    )
    .bind(scan.network_id)
    .fetch_all(&mut *db)
    .await?;
    let gone: BTreeSet<i64> = online
        .into_iter()
        .filter(|(id, ip)| !seen.contains(id) && ip.as_ref().is_some_and(|ip| covered.contains(ip)))
        .map(|(id, _)| id)
        .collect();
    for id in gone {
        sqlx::query("UPDATE discovered_devices SET status = 'offline' WHERE id = ?")
            .bind(id)
            .execute(&mut *db)
            .await?;
        event(db, scan, id, DeviceEventKind::Offline, None, now).await?;
    }
    Ok(())
}

async fn store_device(
    db: &mut SqliteConnection,
    scan: &ScanSession,
    key: &str,
    group: &[HostObservation],
    now: i64,
) -> sqlx::Result<i64> {
    // A device first seen without a MAC keeps its history once the MAC becomes known.
    if key.starts_with("mac:") {
        for host in group {
            sqlx::query(
                "UPDATE discovered_devices SET identity_key = ?1 WHERE network_id = ?2 AND identity_key = ?3
                 AND NOT EXISTS (SELECT 1 FROM discovered_devices WHERE network_id = ?2 AND identity_key = ?1)",
            )
            .bind(key)
            .bind(scan.network_id)
            .bind(format!("ip:{}", host.ip))
            .execute(&mut *db)
            .await?;
        }
    }
    let known: Option<(i64, String)> =
        sqlx::query_as("SELECT id, status FROM discovered_devices WHERE network_id = ? AND identity_key = ?")
            .bind(scan.network_id)
            .bind(key)
            .fetch_optional(&mut *db)
            .await?;

    let first = |pick: fn(&HostObservation) -> Option<&String>| group.iter().find_map(pick);
    let named = group.iter().find(|host| host.hostname.is_some());
    // The most certain observation speaks for the device, for example the gateway address of a router.
    let best =
        group.iter().max_by_key(|host| (host.category != DeviceCategory::Unknown, host.category_score));
    let category = best.map_or(DeviceCategory::Unknown, |host| host.category);

    // A quick scan that learned less must not erase what a detailed one found out.
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO discovered_devices
           (network_id, identity_key, hostname, hostname_source, vendor, category, category_score,
            category_evidence, os_name, os_evidence, status, last_rtt_us, is_this_computer,
            first_seen_at, last_seen_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'online', ?11, ?12, ?13, ?13)
         ON CONFLICT (network_id, identity_key) DO UPDATE SET
           hostname_source = CASE WHEN excluded.hostname IS NULL THEN hostname_source ELSE excluded.hostname_source END,
           hostname = coalesce(excluded.hostname, hostname),
           vendor = coalesce(excluded.vendor, vendor),
           category_score = CASE WHEN excluded.category = 'unknown' AND category <> 'unknown'
                                 THEN category_score ELSE excluded.category_score END,
           category_evidence = CASE WHEN excluded.category = 'unknown' AND category <> 'unknown'
                                    THEN category_evidence ELSE excluded.category_evidence END,
           category = CASE WHEN excluded.category = 'unknown' THEN category ELSE excluded.category END,
           os_evidence = CASE WHEN excluded.os_name IS NULL THEN os_evidence ELSE excluded.os_evidence END,
           os_name = coalesce(excluded.os_name, os_name),
           status = 'online', last_rtt_us = excluded.last_rtt_us,
           is_this_computer = excluded.is_this_computer, last_seen_at = excluded.last_seen_at
         RETURNING id",
    )
    .bind(scan.network_id)
    .bind(key)
    .bind(named.and_then(|host| host.hostname.as_ref()))
    .bind(named.and_then(|host| host.hostname_source.as_ref()).map(to_text))
    .bind(first(|host| host.vendor.as_ref()))
    .bind(to_text(&category))
    .bind(best.map_or(0, |host| host.category_score))
    .bind(json(&best.map(|host| host.category_evidence.as_slice()).unwrap_or_default()))
    .bind(first(|host| host.os_name.as_ref()))
    .bind(first(|host| host.os_evidence.as_ref()))
    .bind(group.iter().filter_map(|host| host.rtt_us).min())
    .bind(group.iter().any(HostObservation::is_this_computer))
    .bind(now)
    .fetch_one(&mut *db)
    .await?;

    store_addresses(db, scan, id, known.is_some(), group, now).await?;
    match known.as_ref().map(|(_, status)| status.as_str()) {
        None => event(db, scan, id, DeviceEventKind::Discovered, None, now).await?,
        Some("offline") => event(db, scan, id, DeviceEventKind::Online, None, now).await?,
        Some(_) => {}
    }
    store_ports(db, scan, id, group, now).await?;
    store_services(db, id, group, now).await?;
    for host in group {
        sqlx::query(
            "INSERT INTO scan_observations (scan_id, device_id, ip, rtt_us, methods_json, observed_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(scan.id)
        .bind(id)
        .bind(host.ip.to_string())
        .bind(host.rtt_us)
        .bind(json(&host.seen_by))
        .bind(now)
        .execute(&mut *db)
        .await?;
    }
    Ok(id)
}

async fn store_addresses(
    db: &mut SqliteConnection,
    scan: &ScanSession,
    id: i64,
    is_known: bool,
    group: &[HostObservation],
    now: i64,
) -> sqlx::Result<()> {
    let before: Vec<String> =
        sqlx::query_scalar("SELECT ip FROM device_interfaces WHERE device_id = ? AND ip IS NOT NULL")
            .bind(id)
            .fetch_all(&mut *db)
            .await?;
    let current: Vec<String> = group.iter().map(|host| host.ip.to_string()).collect();
    if is_known && !before.iter().any(|ip| current.contains(ip)) {
        let change = format!("{} → {}", before.join(", "), current.join(", "));
        event(db, scan, id, DeviceEventKind::IpChanged, Some(change), now).await?;
    }
    sqlx::query("DELETE FROM device_interfaces WHERE device_id = ?").bind(id).execute(&mut *db).await?;
    for host in group {
        sqlx::query(
            "INSERT INTO device_interfaces (device_id, mac, mac_randomized, ip, source, last_seen_at)
             VALUES (?, ?, ?, ?, 'scan', ?)",
        )
        .bind(id)
        .bind(&host.mac)
        .bind(host.mac.as_deref().is_some_and(is_randomized_mac))
        .bind(host.ip.to_string())
        .bind(now)
        .execute(&mut *db)
        .await?;
    }
    Ok(())
}

async fn store_ports(
    db: &mut SqliteConnection,
    scan: &ScanSession,
    id: i64,
    group: &[HostObservation],
    now: i64,
) -> sqlx::Result<()> {
    if !scan.config.has(DiscoveryMethod::TcpPorts) || group.iter().all(|host| host.open_ports.is_none()) {
        return Ok(());
    }
    // Ports outside this scan's list keep their last known state.
    for port in &scan.config.ports {
        sqlx::query("DELETE FROM device_ports WHERE device_id = ? AND protocol = 'tcp' AND port = ?")
            .bind(id)
            .bind(port)
            .execute(&mut *db)
            .await?;
    }
    for open in group.iter().flat_map(|host| host.open_ports.iter().flatten()) {
        sqlx::query(
            "INSERT INTO device_ports (device_id, protocol, port, state, service, service_source, last_seen_at)
             VALUES (?, 'tcp', ?, 'open', ?, ?, ?) ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(open.port)
        .bind(&open.service)
        .bind(open.service_source.as_ref().map(to_text))
        .bind(now)
        .execute(&mut *db)
        .await?;
    }
    Ok(())
}

async fn store_services(
    db: &mut SqliteConnection,
    id: i64,
    group: &[HostObservation],
    now: i64,
) -> sqlx::Result<()> {
    let services: BTreeSet<_> = group.iter().flat_map(|host| &host.services).collect();
    if services.is_empty() {
        return Ok(()); // announcements get lost easily, so silence proves nothing
    }
    sqlx::query("DELETE FROM device_services WHERE device_id = ?").bind(id).execute(&mut *db).await?;
    for service in services {
        sqlx::query(
            "INSERT INTO device_services (device_id, source, kind, name, last_seen_at) VALUES (?, ?, ?, ?, ?)
             ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(to_text(&service.source))
        .bind(&service.kind)
        .bind(service.name.as_deref().unwrap_or_default())
        .bind(now)
        .execute(&mut *db)
        .await?;
    }
    Ok(())
}

async fn event(
    db: &mut SqliteConnection,
    scan: &ScanSession,
    device_id: i64,
    kind: DeviceEventKind,
    text: Option<String>,
    now: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO device_events (network_id, device_id, kind, detail_json, occurred_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(scan.network_id)
    .bind(device_id)
    .bind(to_text(&kind))
    .bind(text.map_or_else(|| "{}".to_owned(), |text| serde_json::json!({ "text": text }).to_string()))
    .bind(now)
    .execute(db)
    .await
    .map(drop)
}
