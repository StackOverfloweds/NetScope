use netscope_application::{
    AppResult,
    ports::{ActivityRepository, NetworkIdentity},
};
use netscope_domain::activity::ActivityCount;

use super::{Database, failure, networks, now_ms};

/// Normal use stays far below.
const MOST_ROWS: i64 = 500_000;

pub struct SqliteActivityRepository {
    database: Database,
}

impl SqliteActivityRepository {
    pub fn new(database: Database) -> Self {
        Self { database }
    }

    /// Only the devices with the most rows lose their oldest ones, so that one device cannot push
    /// out what is known about the others.
    async fn make_room(&self) -> sqlx::Result<()> {
        let pool = self.database.pool();
        let is_full: Option<i64> = sqlx::query_scalar("SELECT 1 FROM service_activity LIMIT 1 OFFSET ?")
            .bind(MOST_ROWS)
            .fetch_optional(pool)
            .await?;
        if is_full.is_none() {
            return Ok(());
        }
        let clients: Vec<(i64, String, i64)> = sqlx::query_as(
            "SELECT network_id, client, count(*) FROM service_activity GROUP BY network_id, client ORDER BY 3",
        )
        .fetch_all(pool)
        .await?;
        let share = fair_share(&clients.iter().map(|(.., rows)| *rows).collect::<Vec<_>>(), MOST_ROWS);
        for (network_id, client, _) in clients.iter().filter(|(.., rows)| *rows > share) {
            sqlx::query(
                "DELETE FROM service_activity WHERE network_id = ?1 AND client = ?2 AND minute <=
                   (SELECT minute FROM service_activity WHERE network_id = ?1 AND client = ?2
                    ORDER BY minute DESC LIMIT 1 OFFSET ?3)",
            )
            .bind(network_id)
            .bind(client)
            .bind(share)
            .execute(pool)
            .await?;
        }
        Ok(())
    }
}

/// How many rows each device may keep. Expects the smallest first: what they leave goes to the others.
fn fair_share(rows: &[i64], most: i64) -> i64 {
    let (mut left, mut devices) = (most, rows.len() as i64);
    for own in rows {
        if *own > left / devices {
            return left / devices;
        }
        left -= own;
        devices -= 1;
    }
    most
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
                       (network_id, minute, client, label, is_known, device_id, requests, last_at, rx_bytes, tx_bytes)
                     VALUES (?1, ?2, ?3, ?4, ?5,
                       (SELECT d.id FROM discovered_devices d JOIN device_interfaces i ON i.device_id = d.id
                        WHERE d.network_id = ?1 AND i.ip = ?3 ORDER BY i.last_seen_at DESC LIMIT 1), ?6, ?7, ?8, ?9)
                     ON CONFLICT (network_id, minute, client, label) DO UPDATE SET
                       requests = requests + excluded.requests, rx_bytes = rx_bytes + excluded.rx_bytes,
                       tx_bytes = tx_bytes + excluded.tx_bytes, last_at = max(last_at, excluded.last_at),
                       device_id = coalesce(excluded.device_id, device_id)",
                )
                .bind(network_id)
                .bind(count.minute)
                .bind(&count.client)
                .bind(&count.label)
                .bind(count.is_known)
                .bind(count.requests)
                .bind(count.last_at)
                .bind(i64::try_from(count.rx_bytes).unwrap_or(i64::MAX))
                .bind(i64::try_from(count.tx_bytes).unwrap_or(i64::MAX))
                .execute(&mut *transaction)
                .await?;
            }
            transaction.commit().await
        };
        save.await.map_err(failure)
    }

    async fn counts(&self, network_id: i64, since: i64) -> AppResult<Vec<ActivityCount>> {
        type Row = (String, Option<i64>, String, bool, i64, i64, u32, i64, i64);
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT client, device_id, label, is_known, minute, last_at, requests, rx_bytes, tx_bytes FROM service_activity
             WHERE network_id = ? AND minute >= ? ORDER BY minute",
        )
        .bind(network_id)
        .bind(since)
        .fetch_all(self.database.pool())
        .await
        .map_err(failure)?;
        Ok(rows
            .into_iter()
            .map(|(client, device_id, label, is_known, minute, last_at, requests, rx_bytes, tx_bytes)| {
                ActivityCount {
                    client,
                    device_id,
                    label,
                    is_known,
                    minute,
                    last_at,
                    requests,
                    rx_bytes: rx_bytes.unsigned_abs(),
                    tx_bytes: tx_bytes.unsigned_abs(),
                }
            })
            .collect())
    }

    async fn delete_before(&self, time: i64) -> AppResult<()> {
        sqlx::query("DELETE FROM service_activity WHERE minute < ?")
            .bind(time)
            .execute(self.database.pool())
            .await
            .map_err(failure)?;
        self.make_room().await.map_err(failure)
    }
}

#[cfg(test)]
mod tests {
    use super::fair_share;

    #[test]
    fn small_devices_keep_everything() {
        assert_eq!(fair_share(&[10, 20, 1000], 100), 70);
        assert_eq!(fair_share(&[500, 500], 100), 50);
        assert_eq!(fair_share(&[10, 20], 100), 100);
    }
}
