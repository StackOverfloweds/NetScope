use netscope_application::{AppResult, ports::InterfaceRepository};
use netscope_domain::network::{LinkStatus, NetworkInterface};

use super::{Database, failure, now_ms};

pub struct SqliteInterfaceRepository {
    database: Database,
}

impl SqliteInterfaceRepository {
    pub fn new(database: Database) -> Self {
        Self { database }
    }
}

impl InterfaceRepository for SqliteInterfaceRepository {
    async fn save(&self, interfaces: &[NetworkInterface]) -> AppResult<()> {
        let now = now_ms();
        let mut transaction = self.database.pool().begin().await.map_err(failure)?;
        // Interfaces that are gone stay on record (scans refer to them) but are no longer up.
        sqlx::query("UPDATE network_interfaces SET is_up = 0, updated_at = ? WHERE is_up = 1")
            .bind(now)
            .execute(&mut *transaction)
            .await
            .map_err(failure)?;
        for interface in interfaces {
            let addresses: Vec<String> = interface
                .ipv4
                .iter()
                .chain(&interface.ipv6)
                .map(|a| format!("{}/{}", a.address, a.prefix_length))
                .collect();
            sqlx::query(
                "INSERT INTO network_interfaces
                   (os_key, name, kind, mac, is_up, addresses_json, gateway_ip, dns_json, dhcp, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT (os_key) DO UPDATE SET
                   name = excluded.name, kind = excluded.kind, mac = excluded.mac, is_up = excluded.is_up,
                   addresses_json = excluded.addresses_json, gateway_ip = excluded.gateway_ip,
                   dns_json = excluded.dns_json, dhcp = excluded.dhcp, updated_at = excluded.updated_at",
            )
            .bind(&interface.id)
            .bind(&interface.name)
            .bind(interface.kind.as_str())
            .bind(&interface.mac)
            .bind(interface.status == LinkStatus::Up)
            .bind(serde_json::json!(addresses).to_string())
            .bind(interface.gateways.first().map(ToString::to_string))
            .bind(serde_json::json!(interface.dns_servers).to_string())
            .bind(interface.dhcp.as_str())
            .bind(now)
            .execute(&mut *transaction)
            .await
            .map_err(failure)?;
        }
        transaction.commit().await.map_err(failure)
    }
}
