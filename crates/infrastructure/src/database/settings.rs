use std::time::{SystemTime, UNIX_EPOCH};

use netscope_application::{AppError, AppResult, ErrorCode, ports::SettingsRepository};
use netscope_domain::settings::AppSettings;

use super::{Database, failure};

const KEY: &str = "app_settings";

pub struct SqliteSettingsRepository {
    database: Database,
}

impl SqliteSettingsRepository {
    pub fn new(database: Database) -> Self {
        Self { database }
    }
}

impl SettingsRepository for SqliteSettingsRepository {
    async fn load(&self) -> AppResult<Option<AppSettings>> {
        let stored: Option<String> =
            sqlx::query_scalar("SELECT value_json FROM application_settings WHERE key = ?")
                .bind(KEY)
                .fetch_optional(self.database.pool())
                .await
                .map_err(failure)?;
        // Unreadable preferences must not stop the app from starting.
        Ok(stored.and_then(|json| {
            serde_json::from_str(&json)
                .inspect_err(|error| tracing::warn!(%error, "stored settings are unreadable, using defaults"))
                .ok()
        }))
    }

    async fn save(&self, settings: &AppSettings) -> AppResult<()> {
        let json = serde_json::to_string(settings)
            .map_err(|error| AppError::new(ErrorCode::Internal, error.to_string()))?;
        sqlx::query(
            "INSERT INTO application_settings (key, value_json, updated_at) VALUES (?, ?, ?)
             ON CONFLICT (key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
        )
        .bind(KEY)
        .bind(json)
        .bind(now_ms())
        .execute(self.database.pool())
        .await
        .map_err(failure)?;
        Ok(())
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
}
