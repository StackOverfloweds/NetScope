use std::path::Path;

use tracing_appender::{
    non_blocking::WorkerGuard,
    rolling::{InitError, RollingFileAppender, Rotation},
};
use tracing_subscriber::{EnvFilter, fmt, layer::SubscriberExt, util::SubscriberInitExt};

pub type LogGuard = WorkerGuard;

const DAYS_KEPT: usize = 14;

/// Logs to stderr and to a daily file. Keep the guard alive: dropping it flushes and stops file logging.
/// `NETSCOPE_LOG` overrides the level, for example `NETSCOPE_LOG=debug`.
pub fn init(directory: &Path) -> Result<LogGuard, InitError> {
    // The appender prints an error when asked to prune a folder that does not exist yet.
    let _ = std::fs::create_dir_all(directory);
    let file = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("netscope")
        .filename_suffix("log")
        .max_log_files(DAYS_KEPT)
        .build(directory)?;
    let (writer, guard) = tracing_appender::non_blocking(file);
    let filter = EnvFilter::try_from_env("NETSCOPE_LOG").unwrap_or_else(|_| EnvFilter::new("info"));
    // Fails only if a subscriber is already installed, which then keeps working.
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(fmt::layer().with_writer(std::io::stderr))
        .with(fmt::layer().with_ansi(false).with_writer(writer))
        .try_init();
    Ok(guard)
}
