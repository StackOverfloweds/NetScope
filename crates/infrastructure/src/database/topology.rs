use std::collections::HashMap;

use netscope_application::{
    AppError, AppResult, ErrorCode,
    ports::{SnmpProfile, TopologyRepository},
};
use netscope_domain::{
    device::DeviceCategory,
    fingerprint::{Evidence, EvidenceKind},
    topology::{ConnectionType, Fact, Observation, Position, TopologyMap},
};
use sqlx::SqliteConnection;

use super::{
    Database, failure, now_ms,
    scans::audit,
    text::{json, to_text},
};

pub struct SqliteTopologyRepository {
    database: Database,
}

impl SqliteTopologyRepository {
    pub fn new(database: Database) -> Self {
        Self { database }
    }
}

fn not_found() -> AppError {
    AppError::new(ErrorCode::NotFound, "This is no longer in the database")
}

impl TopologyRepository for SqliteTopologyRepository {
    async fn audit(&self, action: &str, target: &str) -> AppResult<()> {
        let mut connection = self.database.pool().acquire().await.map_err(failure)?;
        audit(&mut connection, action, target, now_ms()).await.map_err(failure)
    }

    async fn observations(&self, network_id: i64) -> AppResult<Vec<Observation>> {
        let rows: Vec<(String, i64)> = sqlx::query_as(
            "SELECT fact_json, observed_at FROM topology_facts WHERE network_id = ? ORDER BY id",
        )
        .bind(network_id)
        .fetch_all(self.database.pool())
        .await
        .map_err(failure)?;
        Ok(rows
            .into_iter()
            // Facts written by a newer version are skipped.
            .filter_map(|(fact, observed_at)| {
                Some(Observation { fact: serde_json::from_str(&fact).ok()?, observed_at })
            })
            .collect())
    }

    async fn replace_facts(&self, network_id: i64, source: &str, facts: &[Fact]) -> AppResult<()> {
        let mut transaction = self.database.pool().begin().await.map_err(failure)?;
        sqlx::query("DELETE FROM topology_facts WHERE network_id = ? AND source = ?")
            .bind(network_id)
            .bind(source)
            .execute(&mut *transaction)
            .await
            .map_err(failure)?;
        let now = now_ms();
        for fact in facts {
            sqlx::query(
                "INSERT INTO topology_facts (network_id, source, fact_json, observed_at) VALUES (?, ?, ?, ?)",
            )
            .bind(network_id)
            .bind(source)
            .bind(json(fact))
            .bind(now)
            .execute(&mut *transaction)
            .await
            .map_err(failure)?;
        }
        transaction.commit().await.map_err(failure)
    }

    async fn sync(&self, network_id: i64, map: &mut TopologyMap) -> AppResult<()> {
        let mut transaction = self.database.pool().begin().await.map_err(failure)?;
        sync(&mut transaction, network_id, map).await.map_err(failure)?;
        transaction.commit().await.map_err(failure)
    }

    async fn place(&self, network_id: i64, node: Option<&str>, position: Option<Position>) -> AppResult<()> {
        sqlx::query(
            "UPDATE topology_nodes SET pos_x = ?1, pos_y = ?2
             WHERE network_id = ?3 AND (?4 IS NULL OR node_key = ?4)",
        )
        .bind(position.map(|position| position.x))
        .bind(position.map(|position| position.y))
        .bind(network_id)
        .bind(node)
        .execute(self.database.pool())
        .await
        .map(drop)
        .map_err(failure)
    }

    async fn set_link(
        &self,
        network_id: i64,
        a: i64,
        b: i64,
        connection: Option<ConnectionType>,
    ) -> AppResult<()> {
        let facts: Vec<Fact> =
            connection.map(|connection| Fact::Link { a, b, connection }).into_iter().collect();
        self.replace_facts(network_id, &format!("user:{a}:{b}"), &facts).await
    }

    async fn identify(&self, device_id: i64, category: DeviceCategory, reason: &str) -> AppResult<()> {
        let evidence =
            vec![Evidence { kind: EvidenceKind::Explicit, category, points: 100, text: reason.to_owned() }];
        // Being the gateway is a role in this network, which says more than the kind of device.
        sqlx::query(
            "UPDATE discovered_devices SET category = ?, category_score = 100, category_evidence = ?
             WHERE id = ? AND category <> 'gateway'",
        )
        .bind(to_text(&category))
        .bind(json(&evidence))
        .bind(device_id)
        .execute(self.database.pool())
        .await
        .map(drop)
        .map_err(failure)
    }

    async fn snmp_profiles(&self) -> AppResult<Vec<SnmpProfile>> {
        let pool = self.database.pool();
        let rows: Vec<(i64, String, String)> =
            sqlx::query_as("SELECT id, name, version FROM snmp_profiles ORDER BY name")
                .fetch_all(pool)
                .await
                .map_err(failure)?;
        let targets: Vec<(i64, i64)> = sqlx::query_as("SELECT profile_id, device_id FROM snmp_targets")
            .fetch_all(pool)
            .await
            .map_err(failure)?;
        Ok(rows
            .into_iter()
            .map(|(id, name, version)| SnmpProfile {
                id,
                name,
                version,
                device_ids: targets.iter().filter(|(profile, _)| *profile == id).map(|(_, id)| *id).collect(),
            })
            .collect())
    }

    async fn add_snmp_profile(&self, name: &str, version: &str, reference: &str) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO snmp_profiles (name, version, credential_ref, created_at) VALUES (?, ?, ?, ?)",
        )
        .bind(name)
        .bind(version)
        .bind(reference)
        .bind(now_ms())
        .execute(self.database.pool())
        .await
        .map(drop)
        .map_err(failure)
    }

    async fn delete_snmp_profile(&self, id: i64) -> AppResult<String> {
        sqlx::query_scalar("DELETE FROM snmp_profiles WHERE id = ? RETURNING credential_ref")
            .bind(id)
            .fetch_optional(self.database.pool())
            .await
            .map_err(failure)?
            .ok_or_else(not_found)
    }

    async fn assign_snmp_profile(&self, device_id: i64, profile_id: Option<i64>) -> AppResult<()> {
        let query = match profile_id {
            Some(profile_id) => sqlx::query(
                "INSERT INTO snmp_targets (device_id, profile_id) VALUES (?1, ?2)
                 ON CONFLICT (device_id) DO UPDATE SET profile_id = excluded.profile_id",
            )
            .bind(device_id)
            .bind(profile_id),
            None => sqlx::query("DELETE FROM snmp_targets WHERE device_id = ?").bind(device_id),
        };
        query.execute(self.database.pool()).await.map(drop).map_err(failure)
    }

    async fn snmp_targets(&self, network_id: i64) -> AppResult<Vec<(i64, String)>> {
        sqlx::query_as(
            "SELECT t.device_id, p.credential_ref FROM snmp_targets t
             JOIN snmp_profiles p ON p.id = t.profile_id
             JOIN discovered_devices d ON d.id = t.device_id WHERE d.network_id = ? ORDER BY t.device_id",
        )
        .bind(network_id)
        .fetch_all(self.database.pool())
        .await
        .map_err(failure)
    }
}

async fn sync(db: &mut SqliteConnection, network_id: i64, map: &mut TopologyMap) -> sqlx::Result<()> {
    let mut ids: HashMap<String, i64> = HashMap::new();
    for node in &mut map.nodes {
        let (id, x, y): (i64, Option<f64>, Option<f64>) = sqlx::query_as(
            "INSERT INTO topology_nodes (network_id, kind, device_id, node_key, label) VALUES (?, ?, ?, ?, ?)
             ON CONFLICT (network_id, node_key) DO UPDATE SET label = excluded.label
             RETURNING id, pos_x, pos_y",
        )
        .bind(network_id)
        .bind(to_text(&node.kind))
        .bind(node.device.as_ref().map(|device| device.id))
        .bind(&node.id)
        .bind(&node.label)
        .fetch_one(&mut *db)
        .await?;
        node.position = x.zip(y).map(|(x, y)| Position { x, y });
        ids.insert(node.id.clone(), id);
    }
    let mut current = vec![];
    for edge in &mut map.edges {
        // The direction only matters for drawing, so it must not make a known link look new.
        let (a, b) = (ids[&edge.source], ids[&edge.target]);
        let (id, first_seen_at): (i64, i64) = sqlx::query_as(
            "INSERT INTO topology_edges (network_id, source_node_id, target_node_id, connection_type,
               confidence, source_port, target_port, first_seen_at, last_verified_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (source_node_id, target_node_id, connection_type) DO UPDATE SET
               confidence = excluded.confidence, source_port = excluded.source_port,
               target_port = excluded.target_port, last_verified_at = excluded.last_verified_at
             RETURNING id, first_seen_at",
        )
        .bind(network_id)
        .bind(a.min(b))
        .bind(a.max(b))
        .bind(to_text(&edge.connection))
        .bind(to_text(&edge.confidence))
        .bind(if a < b { &edge.source_port } else { &edge.target_port })
        .bind(if a < b { &edge.target_port } else { &edge.source_port })
        .bind(edge.first_seen_at)
        .bind(edge.last_verified_at)
        .fetch_one(&mut *db)
        .await?;
        edge.first_seen_at = first_seen_at;
        current.push(id);
    }
    sqlx::query(
        "DELETE FROM topology_edges WHERE network_id = ? AND id NOT IN (SELECT value FROM json_each(?))",
    )
    .bind(network_id)
    .bind(json(&current))
    .execute(&mut *db)
    .await?;
    // A node that vanished keeps its place if the user gave it one.
    let nodes: Vec<i64> = ids.into_values().collect();
    sqlx::query(
        "DELETE FROM topology_nodes WHERE network_id = ? AND pos_x IS NULL
         AND id NOT IN (SELECT value FROM json_each(?))",
    )
    .bind(network_id)
    .bind(json(&nodes))
    .execute(&mut *db)
    .await
    .map(drop)
}
