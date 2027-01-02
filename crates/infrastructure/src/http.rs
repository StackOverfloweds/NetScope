//! How NetScope talks to web servers.

use std::{sync::Arc, time::Duration};

use netscope_application::{AppError, AppResult, ErrorCode};
use rustls_platform_verifier::BuilderVerifierExt;

pub const USER_AGENT: &str = concat!("NetScope/", env!("CARGO_PKG_VERSION"));
pub const CONNECT: Duration = Duration::from_secs(10);

pub fn tls() -> AppResult<Arc<rustls::ClientConfig>> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .and_then(BuilderVerifierExt::with_platform_verifier)
        .map_err(|error| AppError::new(ErrorCode::Internal, format!("TLS is not available: {error}")))?;
    Ok(Arc::new(config.with_no_client_auth()))
}

pub fn client(tls: &Arc<rustls::ClientConfig>) -> AppResult<reqwest::Client> {
    build(builder(tls))
}

/// For requests with a password, which another address must never get.
pub fn client_without_redirects(tls: &Arc<rustls::ClientConfig>) -> AppResult<reqwest::Client> {
    build(builder(tls).redirect(reqwest::redirect::Policy::none()))
}

fn builder(tls: &Arc<rustls::ClientConfig>) -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .tls_backend_preconfigured(tls.as_ref().clone())
        .user_agent(USER_AGENT)
        .connect_timeout(CONNECT)
        .read_timeout(CONNECT)
}

fn build(builder: reqwest::ClientBuilder) -> AppResult<reqwest::Client> {
    builder.build().map_err(|error| AppError::new(ErrorCode::Internal, error.to_string()))
}

/// The innermost reason, which is the one that says something.
pub fn reason(error: &dyn std::error::Error) -> String {
    let mut last = error;
    while let Some(source) = last.source() {
        last = source;
    }
    last.to_string()
}
