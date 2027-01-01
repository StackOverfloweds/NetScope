mod activity;
mod devices;
mod diagnostics;
mod interfaces;
mod monitoring;
mod networks;
mod scans;
mod settings;
mod text;
mod topology;

use std::{
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use netscope_application::{AppError, AppResult, ErrorCode};
use sqlx::{
    SqlitePool,
    migrate::Migrator,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};

pub use activity::SqliteActivityRepository;
pub use devices::SqliteDeviceRepository;
pub use diagnostics::SqliteDiagnosticRepository;
pub use interfaces::SqliteInterfaceRepository;
pub use monitoring::SqliteMonitorRepository;
pub use scans::SqliteScanRepository;
pub use settings::SqliteSettingsRepository;
pub use topology::SqliteTopologyRepository;

static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

#[derive(Debug, Clone)]
pub struct Database {
    pool: SqlitePool,
}

impl Database {
    /// Opens the database, creating it and applying pending migrations as needed.
    pub async fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(unavailable)?;
        }
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(Duration::from_secs(5));
        let pool =
            SqlitePoolOptions::new().max_connections(4).connect_with(options).await.map_err(unavailable)?;
        MIGRATOR.run(&pool).await.map_err(unavailable)?;
        Ok(Self { pool })
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    pub async fn close(&self) {
        self.pool.close().await;
    }
}

fn unavailable(error: impl std::fmt::Display) -> AppError {
    AppError::new(ErrorCode::DatabaseUnavailable, format!("The database could not be opened: {error}"))
        .with_remediation(
            "Check that the data folder is writable and the disk is not full, then restart NetScope.",
        )
}

fn failure(error: sqlx::Error) -> AppError {
    AppError::new(ErrorCode::DatabaseFailure, format!("Database operation failed: {error}"))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
}
