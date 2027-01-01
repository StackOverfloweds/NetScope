//! Internet speed with the ndt7 protocol of Measurement Lab, or by downloading a file.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use futures_util::{SinkExt, StreamExt};
use netscope_application::{AppError, AppResult, ErrorCode};
use netscope_domain::diagnostics::{SpeedPhase, SpeedResult, SpeedSource};
use rustls_platform_verifier::BuilderVerifierExt;
use serde::Deserialize;
use tokio::time::{sleep_until, timeout};
use tokio_tungstenite::{
    Connector, MaybeTlsStream, WebSocketStream, connect_async_tls_with_config,
    tungstenite::{
        Message,
        client::IntoClientRequest,
        http::{HeaderValue, header},
        protocol::WebSocketConfig,
    },
};

const LOCATE: &str = "https://locate.measurementlab.net/v2/nearest/ndt/ndt7";
const PROTOCOL: &str = "net.measurementlab.ndt.v7";
const USER_AGENT: &str = concat!("NetScope/", env!("CARGO_PKG_VERSION"));
const CONNECT: Duration = Duration::from_secs(10);
/// The protocol ends each direction after ten seconds, and allows three more.
const LONGEST: Duration = Duration::from_secs(13);
const FILE_SECONDS: Duration = Duration::from_secs(10);
/// Enough for 8 Gbit/s over the length of a file test.
const MOST_FILE_BYTES: u64 = 10_000_000_000;
const SMALLEST_MESSAGE: usize = 1 << 13;
const LARGEST_MESSAGE: usize = 1 << 20;

type Report<'a> = &'a (dyn Fn(SpeedResult) + Send + Sync);
type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

pub async fn measure(source: &SpeedSource, report: &(impl Fn(SpeedResult) + Send + Sync)) -> AppResult<()> {
    let tls = tls()?;
    match source {
        SpeedSource::MLab { .. } => {
            let mut result = started("Measurement Lab (M-Lab)", None);
            report(result.clone());
            // A server may be full, so the next one gets a chance.
            let mut last = unavailable("No Measurement Lab server is available right now");
            for server in nearest(&tls).await? {
                result.server = Some(server.machine);
                result.location = server.location.map(|place| {
                    [place.city, place.country].into_iter().flatten().collect::<Vec<_>>().join(", ")
                });
                let url = |test: &str| server.urls.get(&format!("wss:///ndt/v7/{test}")).cloned();
                let (Some(download), Some(upload)) = (url("download"), url("upload")) else { continue };
                match ndt7(&tls, &download, &upload, result.clone(), report).await {
                    Err(error) => last = error,
                    done => return done,
                }
            }
            Err(last)
        }
        SpeedSource::Own { url } if url.starts_with("ws") => {
            let base = url.split(['?', '#']).next().unwrap_or(url).trim_end_matches('/');
            let base = base.split_once("/ndt/v7").map_or(base, |(base, _)| base);
            let result = started("Your own ndt7 server", host_of(url));
            report(result.clone());
            let (download, upload) = (format!("{base}/ndt/v7/download"), format!("{base}/ndt/v7/upload"));
            ndt7(&tls, &download, &upload, result, report).await
        }
        SpeedSource::Own { url } => file(&tls, url, started("Your own file", host_of(url)), report).await,
    }
}

fn started(provider: &str, server: Option<String>) -> SpeedResult {
    SpeedResult {
        phase: SpeedPhase::Connecting,
        provider: provider.into(),
        server,
        location: None,
        download_bps: None,
        upload_bps: None,
        downloaded_bytes: 0,
        uploaded_bytes: 0,
        min_rtt_us: None,
    }
}

/// Without a password or path, which the history does not need.
fn host_of(url: &str) -> Option<String> {
    reqwest::Url::parse(url).ok()?.host_str().map(str::to_owned)
}

fn unavailable(message: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::DiagnosticFailed, message)
        .with_remediation("Try again later, or use your own server.")
}

fn tls() -> AppResult<Arc<rustls::ClientConfig>> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .and_then(BuilderVerifierExt::with_platform_verifier)
        .map_err(|error| AppError::new(ErrorCode::Internal, format!("TLS is not available: {error}")))?;
    Ok(Arc::new(config.with_no_client_auth()))
}

fn client(tls: &Arc<rustls::ClientConfig>) -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .tls_backend_preconfigured(tls.as_ref().clone())
        .user_agent(USER_AGENT)
        .connect_timeout(CONNECT)
        .read_timeout(CONNECT)
        .build()
        .map_err(|error| AppError::new(ErrorCode::Internal, error.to_string()))
}

/// The innermost reason, which is the one that says something.
fn reason(error: &dyn std::error::Error) -> String {
    let mut last = error;
    while let Some(source) = last.source() {
        last = source;
    }
    last.to_string()
}

#[derive(Deserialize)]
struct Nearest {
    #[serde(default)]
    results: Vec<Server>,
}

#[derive(Deserialize)]
struct Server {
    machine: String,
    location: Option<Place>,
    urls: std::collections::HashMap<String, String>,
}

#[derive(Deserialize)]
struct Place {
    city: Option<String>,
    country: Option<String>,
}

async fn nearest(tls: &Arc<rustls::ClientConfig>) -> AppResult<Vec<Server>> {
    let failed = |error: reqwest::Error| {
        unavailable(format!("Measurement Lab could not be reached: {}", reason(&error)))
    };
    let response = client(tls)?.get(LOCATE).send().await.and_then(|response| response.error_for_status());
    let response = response.map_err(failed)?;
    if response.status() == reqwest::StatusCode::NO_CONTENT {
        return Err(unavailable("Measurement Lab allows 40 tests per day, and this limit is reached"));
    }
    Ok(response.json::<Nearest>().await.map_err(failed)?.results)
}

/// What an ndt7 server tells about the connection. Times are in microseconds.
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct Measurement {
    #[serde(rename = "TCPInfo")]
    tcp_info: Option<TcpInfo>,
    app_info: Option<AppInfo>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct TcpInfo {
    bytes_received: Option<u64>,
    elapsed_time: Option<u64>,
    #[serde(rename = "MinRTT")]
    min_rtt: Option<u32>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct AppInfo {
    num_bytes: u64,
    elapsed_time: u64,
}

impl Measurement {
    /// Bytes that arrived at the server, and the time that took.
    fn received(&self) -> Option<(u64, Duration)> {
        let tcp = self.tcp_info.as_ref().and_then(|tcp| Some((tcp.bytes_received?, tcp.elapsed_time?)));
        let (bytes, micros) =
            tcp.or_else(|| self.app_info.as_ref().map(|app| (app.num_bytes, app.elapsed_time)))?;
        (micros > 0).then(|| (bytes, Duration::from_micros(micros)))
    }
}

fn bits_per_second(bytes: u64, time: Duration) -> Option<u64> {
    let micros = time.as_micros();
    (micros > 0).then(|| u64::try_from(u128::from(bytes) * 8_000_000 / micros).unwrap_or(u64::MAX))
}

async fn open(tls: &Arc<rustls::ClientConfig>, url: &str) -> AppResult<Socket> {
    let failed =
        |reason: String| unavailable(format!("The speed test server could not be reached: {reason}"));
    let mut request = url.into_client_request().map_err(|error| failed(error.to_string()))?;
    let headers = request.headers_mut();
    headers.insert(header::SEC_WEBSOCKET_PROTOCOL, HeaderValue::from_static(PROTOCOL));
    headers.insert(header::USER_AGENT, HeaderValue::from_static(USER_AGENT));
    // Without a small limit, an upload would mostly measure how fast memory fills up.
    let config = WebSocketConfig::default().write_buffer_size(0).max_write_buffer_size(2 * LARGEST_MESSAGE);
    let connector = Connector::Rustls(Arc::clone(tls));
    let opened =
        timeout(CONNECT, connect_async_tls_with_config(request, Some(config), true, Some(connector)));
    match opened.await {
        Ok(Ok((socket, _))) => Ok(socket),
        Ok(Err(error)) => Err(failed(reason(&error))),
        Err(_) => Err(failed("no answer".into())),
    }
}

async fn ndt7(
    tls: &Arc<rustls::ClientConfig>,
    download: &str,
    upload: &str,
    mut result: SpeedResult,
    report: Report<'_>,
) -> AppResult<()> {
    let socket = open(tls, download).await?;
    result.phase = SpeedPhase::Downloading;
    report(result.clone());
    receive(socket, &mut result, report).await;
    if result.downloaded_bytes == 0 {
        return Err(unavailable("The speed test server sent no data"));
    }

    let socket = open(tls, upload).await?;
    result.phase = SpeedPhase::Uploading;
    report(result.clone());
    send(socket, &mut result, report).await;
    if result.upload_bps.is_none() {
        return Err(unavailable("The speed test server did not confirm any upload"));
    }
    result.phase = SpeedPhase::Finished;
    report(result);
    Ok(())
}

async fn receive(mut socket: Socket, result: &mut SpeedResult, report: Report<'_>) {
    let started = Instant::now();
    let end = tokio::time::Instant::now() + LONGEST;
    loop {
        let message = tokio::select! {
            message = socket.next() => message,
            () = sleep_until(end) => break,
        };
        match message {
            Some(Ok(Message::Binary(data))) => {
                result.downloaded_bytes += data.len() as u64;
                result.download_bps = bits_per_second(result.downloaded_bytes, started.elapsed());
                report(result.clone());
            }
            Some(Ok(Message::Text(text))) => {
                let measurement: Measurement = serde_json::from_str(&text).unwrap_or_default();
                result.min_rtt_us = measurement.tcp_info.and_then(|tcp| tcp.min_rtt).or(result.min_rtt_us);
            }
            Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_))) => {}
            // The server ends the test, sometimes without saying goodbye.
            Some(Ok(Message::Close(_)) | Err(_)) | None => break,
        }
    }
    let _ = timeout(Duration::from_secs(1), socket.close(None)).await;
}

async fn send(socket: Socket, result: &mut SpeedResult, report: Report<'_>) {
    let (mut sink, mut stream) = socket.split();
    let end = tokio::time::Instant::now() + LONGEST;
    let sender = async {
        // Random enough that no device on the way can compress it.
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        let block: Vec<u8> = std::iter::repeat_with(|| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_ne_bytes()
        })
        .take(LARGEST_MESSAGE / 8)
        .flatten()
        .collect();
        let data = tokio_tungstenite::tungstenite::Bytes::from(block);
        let (mut size, mut sent) = (SMALLEST_MESSAGE, 0_usize);
        while sink.send(Message::Binary(data.slice(..size))).await.is_ok() {
            sent += size;
            // Larger messages cost less work on fast connections.
            if size < LARGEST_MESSAGE && sent >= 16 * size {
                size *= 2;
            }
        }
    };
    let receiver = async {
        while let Some(Ok(message)) = stream.next().await {
            let Message::Text(text) = message else {
                if matches!(message, Message::Close(_)) {
                    break;
                }
                continue;
            };
            let measurement: Measurement = serde_json::from_str(&text).unwrap_or_default();
            if let Some((bytes, time)) = measurement.received() {
                result.uploaded_bytes = bytes;
                result.upload_bps = bits_per_second(bytes, time);
                report(result.clone());
            }
        }
    };
    tokio::select! {
        ((), ()) = async { tokio::join!(sender, receiver) } => {}
        () = sleep_until(end) => {}
    }
}

async fn file(
    tls: &Arc<rustls::ClientConfig>,
    url: &str,
    mut result: SpeedResult,
    report: Report<'_>,
) -> AppResult<()> {
    report(result.clone());
    // The address can contain a token, which must not end up in the message and the history.
    let failed = |error: reqwest::Error| {
        unavailable(format!("The file could not be downloaded: {}", reason(&error.without_url())))
    };
    let response = client(tls)?
        .get(url)
        // A compressed answer would look faster than the connection is.
        .header(reqwest::header::ACCEPT_ENCODING, "identity")
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(failed)?;
    result.phase = SpeedPhase::Downloading;
    let started = Instant::now();
    let end = tokio::time::Instant::now() + FILE_SECONDS;
    let mut body = response.bytes_stream();
    while result.downloaded_bytes < MOST_FILE_BYTES {
        let chunk = tokio::select! {
            chunk = body.next() => chunk,
            () = sleep_until(end) => break,
        };
        let Some(chunk) = chunk else { break };
        result.downloaded_bytes += chunk.map_err(failed)?.len() as u64;
        result.download_bps = bits_per_second(result.downloaded_bytes, started.elapsed());
        report(result.clone());
    }
    if started.elapsed() < Duration::from_secs(1) {
        return Err(AppError::new(ErrorCode::DiagnosticFailed, "The file is too small to measure the speed")
            .with_remediation("Use a file that takes at least a few seconds, such as 100 MB or more."));
    }
    result.phase = SpeedPhase::Finished;
    report(result);
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn upload_counts_what_arrived_at_the_server() {
        let both = r#"{"AppInfo":{"NumBytes":9,"ElapsedTime":1},"TCPInfo":{"BytesReceived":1250000,"ElapsedTime":1000000,"MinRTT":7000}}"#;
        let (bytes, time) = serde_json::from_str::<Measurement>(both).unwrap().received().unwrap();
        assert_eq!(bits_per_second(bytes, time), Some(10_000_000));
        let app = r#"{"AppInfo":{"NumBytes":500,"ElapsedTime":1000}}"#;
        assert_eq!(serde_json::from_str::<Measurement>(app).unwrap().received().unwrap().0, 500);
        assert!(serde_json::from_str::<Measurement>("{}").unwrap().received().is_none());
    }

    #[test]
    fn keeps_secrets_in_an_address_out_of_the_result() {
        assert_eq!(host_of("https://user:secret@files.example/a?token=1").as_deref(), Some("files.example"));
    }
}
