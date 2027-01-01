use netscope_application::{
    AppResult,
    ports::{ActivityRepository, NetworkIdentity},
};
use netscope_domain::activity::ActivityCount;

use super::{Database, failure, networks, now_ms};

/// Normal use stays far below. Then the oldest minutes go first, whatever a device sends.
const MOST_ROWS: i64 = 500_000;

pub struct SqliteActivityRepository {
    database: Database,
}

impl SqliteActivityRepository {
    pub fn new(database: Database) -> Self {
        Self { database }
    }
}

impl ActivityRepository for SqliteActivityRepository {
    async fn network(&self, network: &NetworkIdentity) -> AppResult<i64> {
        let mut transaction = self.database.pool().begin().await.map_err(failure)?;
        let id = networks::find(&mut transaction, network, now_ms()).await.map_err(failure)?;
        transaction.commit().await.map_err(failure)?;
        Ok(id)
    }

    async fn add(&self, network_id: i64, counts: &[ActivityCount]) -> AppResult<()> {
        let save = async {
            let mut transaction = self.database.pool().begin().await?;
            for count in counts {
                sqlx::query(
                    "INSERT INTO service_activity
                       (network_id, minute, client, label, is_known, device_id, requests, last_at)
                     VALUES (?1, ?2, ?3, ?4, ?5,
                       (SELECT d.id FROM discovered_devices d JOIN device_interfaces i ON i.device_id = d.id
                        WHERE d.network_id = ?1 AND i.ip = ?3 ORDER BY i.last_seen_at DESC LIMIT 1), ?6, ?7)
                     ON CONFLICT (network_id, minute, client, label) DO UPDATE SET
                       requests = requests + excluded.requests, last_at = max(last_at, excluded.last_at),
                       device_id = coalesce(excluded.device_id, device_id)",
                )
                .bind(network_id)
                .bind(count.minute)
                .bind(&count.client)
                .bind(&count.label)
                .bind(count.is_known)
                .bind(count.requests)
                .bind(count.last_at)
                .execute(&mut *transaction)
                .await?;
            }
            transaction.commit().await
        };
        save.await.map_err(failure)
    }

    async fn counts(&self, network_id: i64, since: i64) -> AppResult<Vec<ActivityCount>> {
        type Row = (String, Option<i64>, String, bool, i64, i64, u32);
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT client, device_id, label, is_known, minute, last_at, requests FROM service_activity
             WHERE network_id = ? AND minute >= ? ORDER BY minute",
        )
        .bind(network_id)
        .bind(since)
        .fetch_all(self.database.pool())
        .await
        .map_err(failure)?;
        Ok(rows
            .into_iter()
            .map(|(client, device_id, label, is_known, minute, last_at, requests)| ActivityCount {
                client,
                device_id,
                label,
                is_known,
                minute,
                last_at,
                requests,
            })
            .collect())
    }

    async fn delete_before(&self, time: i64) -> AppResult<()> {
        sqlx::query("DELETE FROM service_activity WHERE minute < ?")
            .bind(time)
            .execute(self.database.pool())
            .await
            .map_err(failure)?;
        sqlx::query(
            "DELETE FROM service_activity WHERE minute <=
               (SELECT minute FROM service_activity ORDER BY minute DESC LIMIT 1 OFFSET ?)",
        )
        .bind(MOST_ROWS)
        .execute(self.database.pool())
        .await
        .map(drop)
        .map_err(failure)
    }
}
