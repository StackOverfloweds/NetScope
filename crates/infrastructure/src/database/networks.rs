use netscope_application::ports::NetworkIdentity;
use sqlx::SqliteConnection;

/// Finds or adds the network. The same address range exists in countless places; the gateway's MAC
/// tells them apart.
pub async fn remember(db: &mut SqliteConnection, network: &NetworkIdentity, now: i64) -> sqlx::Result<i64> {
    let fingerprint = match &network.gateway_mac {
        Some(mac) => format!("{}|{mac}", network.cidr),
        None => format!("{}|{}", network.cidr, network.interface_id),
    };
    sqlx::query_scalar(
        "INSERT INTO networks (fingerprint, label, cidr, gateway_ip, gateway_mac, first_seen_at, last_seen_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
         ON CONFLICT (fingerprint) DO UPDATE SET
           label = coalesce(excluded.label, label), gateway_ip = excluded.gateway_ip,
           last_seen_at = excluded.last_seen_at
         RETURNING id",
    )
    .bind(fingerprint)
    .bind(&network.label)
    .bind(&network.cidr)
    .bind(network.gateway_ip.map(|ip| ip.to_string()))
    .bind(&network.gateway_mac)
    .bind(now)
    .fetch_one(db)
    .await
}

/// Like `remember`, but also recognizes a network whose gateway does not answer.
pub async fn find(db: &mut SqliteConnection, network: &NetworkIdentity, now: i64) -> sqlx::Result<i64> {
    // While the gateway is gone its MAC is unknown, but the network is most likely the same.
    if network.gateway_mac.is_none() {
        let known: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM networks WHERE cidr = ? AND gateway_ip IS ? ORDER BY last_seen_at DESC LIMIT 1",
        )
        .bind(&network.cidr)
        .bind(network.gateway_ip.map(|ip| ip.to_string()))
        .fetch_optional(&mut *db)
        .await?;
        if let Some(id) = known {
            return Ok(id);
        }
    }
    remember(db, network, now).await
}
