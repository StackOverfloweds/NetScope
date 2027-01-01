use std::net::Ipv4Addr;

use netscope_application::{
    AppResult,
    ports::{Metric, MonitorRepository, NetworkIdentity, NewSample},
};
use netscope_domain::monitoring::{History, HistoryPoint, HistoryRange, MonitorEvent, TargetKind};
use sqlx::SqliteConnection;

use super::{
    Database, failure, networks, now_ms,
    text::{from_text, to_text},
};

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
/// Single samples are kept for the charts up to one day, and minutes for those up to one week.
const KEEP_SAMPLES: i64 = DAY + HOUR;
const KEEP_MINUTES: i64 = 8 * DAY;
const POINTS: i64 = 240;
const MOST_EVENTS: i64 = 200;

pub struct SqliteMonitorRepository {
    database: Database,
}

impl SqliteMonitorRepository {
    pub fn new(database: Database) -> Self {
        Self { database }
    }
}

fn column(metric: Metric) -> &'static str {
    match metric {
        Metric::Latency => "latency_us",
        Metric::Dns => "dns_us",
        Metric::Received => "rx_bps",
        Metric::Sent => "tx_bps",
    }
}

/// Recalculates all summaries from this time on, so running it twice does no harm.
async fn summarize(db: &mut SqliteConnection, from: i64) -> sqlx::Result<()> {
    let minute = from / MINUTE * MINUTE;
    sqlx::query(
        "INSERT OR REPLACE INTO monitoring_metrics
           (target_id, metric, resolution_sec, ts, value, min_value, max_value, samples)
         SELECT target_id, metric, 60, ts / 60000 * 60000, avg(value), min(value), max(value), count(value)
         FROM monitoring_metrics WHERE resolution_sec = 0 AND ts >= ?1 GROUP BY target_id, metric, ts / 60000
         UNION ALL
         SELECT target_id, 'loss_pct', 60, ts / 60000 * 60000, 100.0 * sum(value IS NULL) / count(*),
           NULL, NULL, count(*)
         FROM monitoring_metrics
         WHERE resolution_sec = 0 AND ts >= ?1 AND metric IN ('latency_us', 'dns_us')
         GROUP BY target_id, metric, ts / 60000",
    )
    .bind(minute)
    .execute(&mut *db)
    .await?;
    sqlx::query(
        "INSERT OR REPLACE INTO monitoring_metrics
           (target_id, metric, resolution_sec, ts, value, min_value, max_value, samples)
         SELECT target_id, metric, 3600, ts / 3600000 * 3600000, sum(value * samples) / sum(samples),
           min(min_value), max(max_value), sum(samples)
         FROM monitoring_metrics WHERE resolution_sec = 60 AND ts >= ?1
         GROUP BY target_id, metric, ts / 3600000",
    )
    .bind(from / HOUR * HOUR)
    .execute(db)
    .await
    .map(drop)
}

async fn add_event(db: &mut SqliteConnection, network_id: i64, event: &MonitorEvent) -> sqlx::Result<()> {
    let kind = match (event.target, event.is_recovery) {
        (TargetKind::Device, true) => "online",
        (TargetKind::Device, false) => "offline",
        (_, true) => "outage_recovered",
        (_, false) => "outage_started",
    };
    let detail = serde_json::json!({
        "text": "(noticed by monitoring)",
        "target": to_text(&event.target),
        "address": event.address,
        "lastedMs": event.lasted_ms,
    });
    sqlx::query(
        "INSERT INTO device_events (network_id, device_id, kind, detail_json, occurred_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(network_id)
    .bind(event.device_id)
    .bind(kind)
    .bind(detail.to_string())
    .bind(event.occurred_at)
    .execute(&mut *db)
    .await?;
    if let Some(device_id) = event.device_id {
        sqlx::query("UPDATE discovered_devices SET status = ? WHERE id = ?")
            .bind(if event.is_recovery { "online" } else { "offline" })
            .bind(device_id)
            .execute(db)
            .await?;
    }
    Ok(())
}

/// Keeps the list of devices in step with what monitoring sees.
async fn device_answered(
    db: &mut SqliteConnection,
    network_id: i64,
    sample: &NewSample,
    at: i64,
) -> sqlx::Result<()> {
    let device: Option<(i64, String, String)> = sqlx::query_as(
        "SELECT d.id, d.status, t.address FROM monitoring_targets t JOIN discovered_devices d ON d.id = t.device_id
         WHERE t.id = ?",
    )
    .bind(sample.target_id)
    .fetch_optional(&mut *db)
    .await?;
    let Some((id, status, address)) = device else { return Ok(()) };
    if status == "offline" {
        let event = MonitorEvent {
            is_recovery: true,
            target: TargetKind::Device,
            device_id: Some(id),
            address,
            occurred_at: at,
            lasted_ms: None,
        };
        add_event(db, network_id, &event).await?;
    }
    sqlx::query(
        "UPDATE discovered_devices SET status = 'online', last_seen_at = ?, last_rtt_us = ? WHERE id = ?",
    )
    .bind(at)
    .bind(sample.value.map(|value| value as i64))
    .bind(id)
    .execute(db)
    .await
    .map(drop)
}

impl MonitorRepository for SqliteMonitorRepository {
    async fn recover(&self) -> AppResult<()> {
        sqlx::query(
            "UPDATE monitoring_sessions SET status = 'interrupted', ended_at = coalesce(
               (SELECT max(m.ts) FROM monitoring_targets t JOIN monitoring_metrics m ON m.target_id = t.id
                WHERE t.session_id = monitoring_sessions.id), started_at)
             WHERE status IN ('running', 'paused')",
        )
        .execute(self.database.pool())
        .await
        .map(drop)
        .map_err(failure)
    }

    async fn begin_session(&self, network: &NetworkIdentity, interval_ms: u32) -> AppResult<(i64, i64)> {
        let now = now_ms();
        let mut transaction = self.database.pool().begin().await.map_err(failure)?;
        // While the gateway is gone its MAC is unknown, but the network is most likely the same.
        let known: Option<i64> = match &network.gateway_mac {
            Some(_) => None,
            None => sqlx::query_scalar(
                "SELECT id FROM networks WHERE cidr = ? AND gateway_ip IS ? ORDER BY last_seen_at DESC LIMIT 1",
            )
            .bind(&network.cidr)
            .bind(network.gateway_ip.map(|ip| ip.to_string()))
            .fetch_optional(&mut *transaction)
            .await
            .map_err(failure)?,
        };
        let network_id = match known {
            Some(id) => id,
            None => networks::remember(&mut transaction, network, now).await.map_err(failure)?,
        };
        let id = sqlx::query_scalar(
            "INSERT INTO monitoring_sessions (network_id, interval_ms, status, started_at)
             VALUES (?, ?, 'running', ?) RETURNING id",
        )
        .bind(network_id)
        .bind(interval_ms)
        .bind(now)
        .fetch_one(&mut *transaction)
        .await
        .map_err(failure)?;
        transaction.commit().await.map_err(failure)?;
        Ok((id, network_id))
    }

    async fn set_paused(&self, is_paused: bool) -> AppResult<()> {
        let (from, to) = if is_paused { ("running", "paused") } else { ("paused", "running") };
        sqlx::query("UPDATE monitoring_sessions SET status = ? WHERE status = ?")
            .bind(to)
            .bind(from)
            .execute(self.database.pool())
            .await
            .map(drop)
            .map_err(failure)
    }

    async fn end_sessions(&self) -> AppResult<()> {
        sqlx::query(
            "UPDATE monitoring_sessions SET status = 'stopped', ended_at = ? WHERE status IN ('running', 'paused')",
        )
        .bind(now_ms())
        .execute(self.database.pool())
        .await
        .map(drop)
        .map_err(failure)
    }

    async fn add_target(
        &self,
        session_id: i64,
        kind: TargetKind,
        device_id: Option<i64>,
        address: &str,
    ) -> AppResult<i64> {
        sqlx::query_scalar(
            "INSERT INTO monitoring_targets (session_id, kind, device_id, address) VALUES (?, ?, ?, ?)
             ON CONFLICT (session_id, kind, address) DO UPDATE SET device_id = excluded.device_id RETURNING id",
        )
        .bind(session_id)
        .bind(to_text(&kind))
        .bind(device_id)
        .bind(address)
        .fetch_one(self.database.pool())
        .await
        .map_err(failure)
    }

    async fn monitored(&self, network_id: i64) -> AppResult<Vec<(i64, Ipv4Addr)>> {
        let rows: Vec<(i64, String)> = sqlx::query_as(
            "SELECT d.id, i.ip FROM monitored_devices m
             JOIN discovered_devices d ON d.id = m.device_id
             JOIN device_interfaces i ON i.id =
               (SELECT id FROM device_interfaces WHERE device_id = d.id AND ip IS NOT NULL
                ORDER BY last_seen_at DESC, id DESC LIMIT 1)
             WHERE d.network_id = ? ORDER BY m.added_at, d.id",
        )
        .bind(network_id)
        .fetch_all(self.database.pool())
        .await
        .map_err(failure)?;
        Ok(rows.into_iter().filter_map(|(id, ip)| Some((id, ip.parse().ok()?))).collect())
    }

    async fn set_monitored(&self, device_id: i64, is_monitored: bool) -> AppResult<()> {
        let query = if is_monitored {
            sqlx::query("INSERT OR IGNORE INTO monitored_devices (device_id, added_at) VALUES (?, ?)")
                .bind(device_id)
                .bind(now_ms())
        } else {
            sqlx::query("DELETE FROM monitored_devices WHERE device_id = ?").bind(device_id)
        };
        query.execute(self.database.pool()).await.map(drop).map_err(failure)
    }

    async fn record(
        &self,
        network_id: i64,
        at: i64,
        samples: &[NewSample],
        events: &[MonitorEvent],
    ) -> AppResult<()> {
        let save = async {
            let mut transaction = self.database.pool().begin().await?;
            for sample in samples {
                sqlx::query(
                    "INSERT OR REPLACE INTO monitoring_metrics (target_id, metric, ts, value) VALUES (?, ?, ?, ?)",
                )
                .bind(sample.target_id)
                .bind(column(sample.metric))
                .bind(at)
                .bind(sample.value)
                .execute(&mut *transaction)
                .await?;
            }
            for event in events {
                add_event(&mut transaction, network_id, event).await?;
            }
            for sample in samples.iter().filter(|sample| sample.value.is_some()) {
                if sample.metric == Metric::Latency {
                    device_answered(&mut transaction, network_id, sample, at).await?;
                }
            }
            transaction.commit().await
        };
        save.await.map_err(failure)
    }

    async fn maintain(&self, now: i64, keep_days: u32, is_first: bool) -> AppResult<()> {
        // The first time catches up with what was not summarized before the app closed.
        let from = if is_first { now - KEEP_SAMPLES + HOUR } else { now - 3 * MINUTE };
        let keep = i64::from(keep_days) * DAY;
        let work = async {
            let mut transaction = self.database.pool().begin().await?;
            summarize(&mut transaction, from).await?;
            for (resolution, age) in [(0, KEEP_SAMPLES), (60, KEEP_MINUTES.min(keep)), (3600, keep)] {
                sqlx::query("DELETE FROM monitoring_metrics WHERE resolution_sec = ? AND ts < ?")
                    .bind(resolution)
                    .bind(now - age)
                    .execute(&mut *transaction)
                    .await?;
            }
            sqlx::query("DELETE FROM device_events WHERE occurred_at < ?")
                .bind(now - keep)
                .execute(&mut *transaction)
                .await?;
            sqlx::query("DELETE FROM monitoring_sessions WHERE ended_at < ?")
                .bind(now - keep)
                .execute(&mut *transaction)
                .await?;
            transaction.commit().await
        };
        work.await.map_err(failure)
    }

    async fn latest_download(&self, since: i64) -> AppResult<Option<u64>> {
        let bps: Option<f64> = sqlx::query_scalar(
            "SELECT CAST(json_extract(result_json, '$.result.downloadBps') AS REAL) FROM diagnostic_runs
             WHERE kind = 'internet_speed' AND started_at >= ?
               AND json_extract(result_json, '$.status') = 'completed'
               AND json_extract(result_json, '$.result.downloadBps') IS NOT NULL
             ORDER BY started_at DESC LIMIT 1",
        )
        .bind(since)
        .fetch_optional(self.database.pool())
        .await
        .map_err(failure)?;
        Ok(bps.map(|bps| bps as u64))
    }

    async fn history(
        &self,
        network_id: i64,
        kind: TargetKind,
        device_id: Option<i64>,
        range: HistoryRange,
    ) -> AppResult<History> {
        let to = now_ms();
        let length = range.seconds() * 1000;
        let resolution: i64 = match range {
            HistoryRange::Hour | HistoryRange::SixHours | HistoryRange::Day => 0,
            HistoryRange::Week => 60,
            HistoryRange::Month | HistoryRange::Year => 3600,
        };
        let step = (length / POINTS).max(resolution * 1000);
        // Whole steps, so that the points do not move with every request.
        let from = (to - length) / step * step;
        let weight = if resolution == 0 { "(value IS NOT NULL)" } else { "samples" };
        let loss = if resolution == 0 {
            "100.0 * sum(CASE WHEN metric IN ('latency_us','dns_us') THEN value IS NULL END)
               / sum(metric IN ('latency_us','dns_us'))"
        } else {
            "sum(CASE WHEN metric = 'loss_pct' THEN value * samples END) / sum(CASE WHEN metric = 'loss_pct' THEN samples END)"
        };
        let average = |metrics: &str| {
            format!(
                "sum(CASE WHEN metric IN ({metrics}) THEN value * {weight} END)
                   / sum(CASE WHEN metric IN ({metrics}) AND value IS NOT NULL THEN {weight} END)"
            )
        };
        let query = format!(
            "SELECT ts / ?1 * ?1 AS step, {latency}, max(CASE WHEN metric IN ('latency_us','dns_us') THEN coalesce(max_value, value) END),
               {loss}, {rx}, {tx}
             FROM monitoring_metrics
             WHERE resolution_sec = ?2 AND ts >= ?3 AND target_id IN
               (SELECT t.id FROM monitoring_targets t JOIN monitoring_sessions s ON s.id = t.session_id
                WHERE s.network_id = ?4 AND t.kind = ?5 AND t.device_id IS ?6)
             GROUP BY step ORDER BY step",
            latency = average("'latency_us','dns_us'"),
            rx = average("'rx_bps'"),
            tx = average("'tx_bps'"),
        );
        type Row = (i64, Option<f64>, Option<f64>, Option<f64>, Option<f64>, Option<f64>);
        // Only fixed text goes into the query; every value is bound.
        let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(query))
            .bind(step)
            .bind(resolution)
            .bind(from)
            .bind(network_id)
            .bind(to_text(&kind))
            .bind(device_id)
            .fetch_all(self.database.pool())
            .await
            .map_err(failure)?;
        let points = rows
            .into_iter()
            .map(|(at, latency_us, max_latency_us, loss_percent, rx_bps, tx_bps)| HistoryPoint {
                at,
                latency_us,
                max_latency_us,
                loss_percent,
                rx_bps,
                tx_bps,
            })
            .collect();
        Ok(History { from, to, step_ms: step, points })
    }

    async fn events(&self, network_id: i64) -> AppResult<Vec<MonitorEvent>> {
        type Row = (String, Option<i64>, String, String, Option<i64>, i64);
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT kind, device_id, json_extract(detail_json, '$.target'), json_extract(detail_json, '$.address'),
               json_extract(detail_json, '$.lastedMs'), occurred_at
             FROM device_events
             WHERE network_id = ? AND json_extract(detail_json, '$.target') IS NOT NULL
             ORDER BY occurred_at DESC, id DESC LIMIT ?",
        )
        .bind(network_id)
        .bind(MOST_EVENTS)
        .fetch_all(self.database.pool())
        .await
        .map_err(failure)?;
        Ok(rows
            .into_iter()
            .filter_map(|(kind, device_id, target, address, lasted_ms, occurred_at)| {
                Some(MonitorEvent {
                    is_recovery: matches!(kind.as_str(), "online" | "outage_recovered"),
                    target: from_text(&target)?,
                    device_id,
                    address,
                    occurred_at,
                    lasted_ms,
                })
            })
            .collect())
    }
}
