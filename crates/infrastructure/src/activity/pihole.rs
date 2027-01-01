//! Pi-hole 6 keeps a list of requests, which its API returns newest first.

use std::net::IpAddr;

use netscope_application::{AppResult, ports::Lookup};
use reqwest::{Method, StatusCode};
use serde::Deserialize;
use serde_json::json;

use super::{Log, base_of, now_ms, unexpected, unreachable, wrong_password};
use crate::http;

const NAME: &str = "Pi-hole";
const PAGE: usize = 500;
const MOST_PAGES: usize = 10;

#[derive(Deserialize)]
struct Login {
    session: Session,
}

#[derive(Deserialize)]
struct Session {
    valid: bool,
    /// Missing when no password is set.
    sid: Option<String>,
}

#[derive(Deserialize)]
struct Answer {
    queries: Vec<Query>,
}

#[derive(Deserialize)]
struct Query {
    id: i64,
    time: f64,
    domain: String,
    client: Client,
    status: Option<String>,
}

#[derive(Deserialize)]
struct Client {
    ip: String,
}

pub struct PiHole {
    client: reqwest::Client,
    url: String,
    password: String,
    session: Option<String>,
    newest: i64,
}

impl PiHole {
    pub async fn connect(url: &str, password: String) -> AppResult<Self> {
        let base = base_of(url)?;
        // People copy the address of the web page.
        let base = base.trim_end_matches("/admin").trim_end_matches("/login").trim_end_matches("/admin");
        let client = http::client_without_redirects(&http::tls()?)?;
        let mut this = Self { client, url: format!("{base}/api"), password, session: None, newest: 0 };
        this.log_in().await?;
        this.newest = this.page(0, 1).await?.first().map_or(0, |query| query.id);
        Ok(this)
    }

    fn request(&self, method: Method, path: &str) -> reqwest::RequestBuilder {
        let request = self.client.request(method, format!("{}/{path}", self.url));
        match &self.session {
            Some(session) => request.header("X-FTL-SID", session),
            None => request,
        }
    }

    async fn log_in(&mut self) -> AppResult<()> {
        self.session = None;
        let response = self
            .request(Method::POST, "auth")
            .json(&json!({ "password": self.password }))
            .send()
            .await
            .map_err(|error| unreachable(NAME, &error.without_url()))?;
        match response.status() {
            StatusCode::OK => {}
            StatusCode::UNAUTHORIZED | StatusCode::BAD_REQUEST => return Err(wrong_password(NAME)),
            StatusCode::TOO_MANY_REQUESTS => {
                return Err(unexpected(NAME, "too many logins, wait a moment"));
            }
            status => return Err(unexpected(NAME, format!("{status}. Version 6 or newer is needed"))),
        }
        let login: Login = response.json().await.map_err(|error| unexpected(NAME, error.without_url()))?;
        if !login.session.valid {
            return Err(wrong_password(NAME));
        }
        self.session = login.session.sid;
        Ok(())
    }

    async fn page(&mut self, start: usize, length: usize) -> AppResult<Vec<Query>> {
        let path = format!("queries?start={start}&length={length}");
        for is_retry in [false, true] {
            let response = self
                .request(Method::GET, &path)
                .send()
                .await
                .map_err(|error| unreachable(NAME, &error.without_url()))?;
            match response.status() {
                StatusCode::OK => {
                    let answer: Answer =
                        response.json().await.map_err(|error| unexpected(NAME, error.without_url()))?;
                    return Ok(answer.queries);
                }
                // The session ran out.
                StatusCode::UNAUTHORIZED if !is_retry => self.log_in().await?,
                status => return Err(unexpected(NAME, status)),
            }
        }
        Err(wrong_password(NAME))
    }
}

impl Log for PiHole {
    async fn read(&mut self) -> AppResult<Vec<Lookup>> {
        let mut found = vec![];
        let mut newest = self.newest;
        for page in 0..MOST_PAGES {
            let queries = self.page(page * PAGE, PAGE).await?;
            let length = queries.len();
            // After a restart without its database, Pi-hole counts from the beginning.
            if page == 0 && queries.first().is_some_and(|query| query.id < self.newest) {
                (self.newest, newest) = (0, 0);
            }
            let fresh: Vec<_> = queries.into_iter().filter(|query| query.id > self.newest).collect();
            newest = newest.max(fresh.iter().map(|query| query.id).max().unwrap_or(0));
            let is_last = fresh.len() < length || length < PAGE;
            found.extend(fresh.into_iter().filter_map(lookup_of));
            if is_last {
                break;
            }
        }
        self.newest = newest;
        found.reverse();
        Ok(found)
    }

    /// Pi-hole allows only a few sessions at a time.
    async fn close(self) {
        if self.session.is_some()
            && let Err(error) = self.request(Method::DELETE, "auth").send().await
        {
            tracing::warn!(error = %error.without_url(), "the Pi-hole session could not be ended");
        }
    }
}

/// What was blocked was not opened.
fn is_blocked(status: &str) -> bool {
    ["GRAVITY", "REGEX", "DENYLIST", "EXTERNAL_BLOCKED", "SPECIAL_DOMAIN"]
        .iter()
        .any(|blocked| status.starts_with(blocked))
}

fn lookup_of(query: Query) -> Option<Lookup> {
    if query.status.as_deref().is_some_and(is_blocked) {
        return None;
    }
    let client: IpAddr = query.client.ip.parse().ok()?;
    Some(Lookup { at: ((query.time * 1000.0) as i64).min(now_ms()), client, name: query.domain })
}
