use std::collections::HashMap;

use netscope_application::{AppError, AppResult, ErrorCode, ports::DeviceRepository};
use netscope_domain::device::{
    Device, DeviceCategory, DeviceDetail, DeviceEvent, DeviceService, DeviceSighting, DeviceStatus,
    KnownNetwork, OpenPort,
};
use sqlx::{FromRow, SqlitePool};

use super::{
    Database, failure,
    text::{from_text, to_text},
};

pub struct SqliteDeviceRepository {
    database: Database,
}

impl SqliteDeviceRepository {
    pub fn new(database: Database) -> Self {
        Self { database }
    }
}

#[derive(FromRow)]
struct NetworkRow {
    id: i64,
    label: Option<String>,
    cidr: String,
    gateway_ip: Option<String>,
    gateway_mac: Option<String>,
    last_scan_at: Option<i64>,
}

#[derive(FromRow)]
struct DeviceRow {
    id: i64,
    network_id: i64,
    custom_name: Option<String>,
    hostname: Option<String>,
    hostname_source: Option<String>,
    vendor: Option<String>,
    category: String,
    category_score: u8,
    category_evidence: String,
    category_override: Option<String>,
    os_name: Option<String>,
    os_evidence: Option<String>,
    status: String,
    last_rtt_us: Option<u32>,
    first_seen_at: i64,
    last_seen_at: i64,
    is_this_computer: bool,
}

impl From<DeviceRow> for Device {
    fn from(row: DeviceRow) -> Self {
        let detected = from_text(&row.category).unwrap_or_default();
        let manual: Option<DeviceCategory> = row.category_override.as_deref().and_then(from_text);
        Self {
            id: row.id,
            network_id: row.network_id,
            custom_name: row.custom_name,
            hostname: row.hostname,
            hostname_source: row.hostname_source.as_deref().and_then(from_text),
            vendor: row.vendor,
            category: manual.unwrap_or(detected),
            category_is_manual: manual.is_some(),
            detected_category: detected,
            category_score: row.category_score,
            category_evidence: serde_json::from_str(&row.category_evidence).unwrap_or_default(),
            os_name: row.os_name,
            os_evidence: row.os_evidence,
            status: from_text(&row.status).unwrap_or(DeviceStatus::Unknown),
            is_this_computer: row.is_this_computer,
            last_rtt_us: row.last_rtt_us,
            first_seen_at: row.first_seen_at,
            last_seen_at: row.last_seen_at,
            ips: vec![],
            macs: vec![],
            has_randomized_mac: false,
            open_ports: vec![],
        }
    }
}

/// Loads every device of a network, sorted by address.
pub(super) async fn load(pool: &SqlitePool, network_id: i64) -> AppResult<Vec<Device>> {
    let rows: Vec<DeviceRow> = sqlx::query_as("SELECT * FROM discovered_devices WHERE network_id = ?")
        .bind(network_id)
        .fetch_all(pool)
        .await
        .map_err(failure)?;
    let mut devices: HashMap<i64, Device> = rows.into_iter().map(|row| (row.id, row.into())).collect();

    let interfaces: Vec<(i64, Option<String>, Option<String>, bool)> = sqlx::query_as(
        "SELECT i.device_id, i.mac, i.ip, i.mac_randomized FROM device_interfaces i
         JOIN discovered_devices d ON d.id = i.device_id WHERE d.network_id = ? ORDER BY i.id",
    )
    .bind(network_id)
    .fetch_all(pool)
    .await
    .map_err(failure)?;
    for (id, mac, ip, is_randomized) in interfaces {
        let Some(device) = devices.get_mut(&id) else { continue };
        device.has_randomized_mac |= is_randomized;
        if let Some(mac) = mac.filter(|mac| !device.macs.contains(mac)) {
            device.macs.push(mac);
        }
        if let Some(ip) = ip.and_then(|ip| ip.parse().ok()).filter(|ip| !device.ips.contains(ip)) {
            device.ips.push(ip);
        }
    }

    let ports: Vec<(i64, u16, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT p.device_id, p.port, p.service, p.service_source FROM device_ports p
         JOIN discovered_devices d ON d.id = p.device_id
         WHERE d.network_id = ? AND p.state = 'open' ORDER BY p.port",
    )
    .bind(network_id)
    .fetch_all(pool)
    .await
    .map_err(failure)?;
    for (id, port, service, source) in ports {
        if let Some(device) = devices.get_mut(&id) {
            let service_source = source.as_deref().and_then(from_text);
            device.open_ports.push(OpenPort { port, service, service_source });
        }
    }

    let mut devices: Vec<Device> = devices.into_values().collect();
    for device in &mut devices {
        device.ips.sort_unstable();
    }
    devices.sort_by(|a, b| (a.ips.first(), a.id).cmp(&(b.ips.first(), b.id)));
    Ok(devices)
}

fn not_found() -> AppError {
    AppError::new(ErrorCode::NotFound, "This device is no longer in the database")
}

impl DeviceRepository for SqliteDeviceRepository {
    async fn networks(&self) -> AppResult<Vec<KnownNetwork>> {
        let rows: Vec<NetworkRow> =
            sqlx::query_as("SELECT *, (SELECT max(started_at) FROM scan_sessions WHERE network_id = networks.id) AS last_scan_at
             FROM networks ORDER BY last_seen_at DESC, id DESC")
                .fetch_all(self.database.pool())
                .await
                .map_err(failure)?;
        Ok(rows
            .into_iter()
            .map(|row| KnownNetwork {
                id: row.id,
                label: row.label,
                cidr: row.cidr,
                gateway_ip: row.gateway_ip,
                gateway_mac: row.gateway_mac,
                last_scan_at: row.last_scan_at,
            })
            .collect())
    }

    async fn devices(&self, network_id: i64) -> AppResult<Vec<Device>> {
        load(self.database.pool(), network_id).await
    }

    async fn device(&self, id: i64) -> AppResult<DeviceDetail> {
        let pool = self.database.pool();
        let network_id: i64 = sqlx::query_scalar("SELECT network_id FROM discovered_devices WHERE id = ?")
            .bind(id)
            .fetch_optional(pool)
            .await
            .map_err(failure)?
            .ok_or_else(not_found)?;
        let device =
            load(pool, network_id).await?.into_iter().find(|device| device.id == id).ok_or_else(not_found)?;

        let services: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT source, kind, name FROM device_services WHERE device_id = ? ORDER BY source, kind, name",
        )
        .bind(id)
        .fetch_all(pool)
        .await
        .map_err(failure)?;
        let sightings: Vec<(i64, String, Option<u32>, String, i64)> = sqlx::query_as(
            "SELECT scan_id, ip, rtt_us, methods_json, observed_at FROM scan_observations
             WHERE device_id = ? ORDER BY observed_at DESC LIMIT 100",
        )
        .bind(id)
        .fetch_all(pool)
        .await
        .map_err(failure)?;
        let events: Vec<(String, String, i64)> = sqlx::query_as(
            "SELECT kind, detail_json, occurred_at FROM device_events
             WHERE device_id = ? ORDER BY occurred_at DESC, id DESC LIMIT 100",
        )
        .bind(id)
        .fetch_all(pool)
        .await
        .map_err(failure)?;

        Ok(DeviceDetail {
            network_id,
            device,
            services: services
                .into_iter()
                .filter_map(|(source, kind, name)| {
                    Some(DeviceService {
                        source: from_text(&source)?,
                        kind,
                        name: Some(name).filter(|n| !n.is_empty()),
                    })
                })
                .collect(),
            sightings: sightings
                .into_iter()
                .filter_map(|(scan_id, ip, rtt_us, methods, observed_at)| {
                    let seen_by = serde_json::from_str(&methods).unwrap_or_default();
                    Some(DeviceSighting { scan_id, ip: ip.parse().ok()?, rtt_us, seen_by, observed_at })
                })
                .collect(),
            events: events
                .into_iter()
                .filter_map(|(kind, detail, occurred_at)| {
                    let detail: serde_json::Value = serde_json::from_str(&detail).unwrap_or_default();
                    let detail = detail.get("text").and_then(|text| text.as_str()).map(str::to_owned);
                    Some(DeviceEvent { kind: from_text(&kind)?, detail, occurred_at })
                })
                .collect(),
        })
    }

    async fn correct(
        &self,
        id: i64,
        custom_name: Option<String>,
        category: Option<DeviceCategory>,
    ) -> AppResult<()> {
        let name = custom_name.map(|name| name.trim().to_owned()).filter(|name| !name.is_empty());
        let result =
            sqlx::query("UPDATE discovered_devices SET custom_name = ?, category_override = ? WHERE id = ?")
                .bind(name)
                .bind(category.as_ref().map(to_text))
                .bind(id)
                .execute(self.database.pool())
                .await
                .map_err(failure)?;
        if result.rows_affected() == 0 { Err(not_found()) } else { Ok(()) }
    }
}
