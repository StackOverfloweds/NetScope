//! Learns which names devices look up: from an own DNS server, AdGuard Home or Pi-hole.

mod adguard;
mod own_server;
mod pihole;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use netscope_application::{
    AppError, AppResult, ErrorCode,
    ports::{Lookup, LookupSource, SourceConfig},
};
use tokio::sync::mpsc;

use crate::http;

const POLL_EVERY: Duration = Duration::from_secs(3);

pub type Lookups = mpsc::Sender<AppResult<Vec<Lookup>>>;

pub struct DnsLookupSource;

impl LookupSource for DnsLookupSource {
    async fn open(&self, config: SourceConfig) -> AppResult<mpsc::Receiver<AppResult<Vec<Lookup>>>> {
        let (sender, receiver) = mpsc::channel(1024);
        match config {
            SourceConfig::OwnServer { address, port, networks, upstreams } => {
                own_server::start(address, port, networks, upstreams, sender).await?;
            }
            SourceConfig::AdguardHome { url, username, password } => {
                let source = adguard::Adguard::connect(&url, username, password).await?;
                tokio::spawn(poll(source, sender));
            }
            SourceConfig::PiHole { url, password } => {
                let source = pihole::PiHole::connect(&url, password).await?;
                tokio::spawn(poll(source, sender));
            }
        }
        Ok(receiver)
    }
}

/// A server whose list of requests is read again and again.
trait Log: Send + 'static {
    /// What was added since the last time.
    fn read(&mut self) -> impl Future<Output = AppResult<Vec<Lookup>>> + Send;
    fn close(self) -> impl Future<Output = ()> + Send;
}

async fn poll(mut log: impl Log, sender: Lookups) {
    loop {
        tokio::select! {
            () = sender.closed() => break,
            () = tokio::time::sleep(POLL_EVERY) => {}
        }
        if sender.send(log.read().await).await.is_err() {
            break;
        }
    }
    log.close().await;
}

/// `server` is the name that the user knows it by.
fn unreachable(server: &str, error: &reqwest::Error) -> AppError {
    AppError::new(
        ErrorCode::ActivityFailed,
        format!("{server} could not be reached: {}", http::reason(error)),
    )
    .with_remediation("Check the address, and whether it is running.")
}

fn unexpected(server: &str, detail: impl std::fmt::Display) -> AppError {
    AppError::new(ErrorCode::ActivityFailed, format!("{server} gave an unexpected answer: {detail}"))
        .with_remediation(format!("Check that the address belongs to {server}."))
}

fn wrong_password(server: &str) -> AppError {
    AppError::new(ErrorCode::ActivityFailed, format!("{server} did not accept the user name or password"))
}

fn base_of(url: &str) -> AppResult<String> {
    let parsed = reqwest::Url::parse(url.trim()).ok().filter(|url| {
        matches!(url.scheme(), "http" | "https") && url.username().is_empty() && url.password().is_none()
    });
    match parsed {
        Some(url) => Ok(url.as_str().trim_end_matches('/').to_owned()),
        None => Err(AppError::new(
            ErrorCode::ActivityRejected,
            "Enter an address that starts with http:// or https://, for example http://192.0.2.5",
        )),
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
}
