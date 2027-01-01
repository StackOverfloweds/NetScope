//! AdGuard Home keeps a list of requests, which its API returns newest first.

use std::net::IpAddr;

use netscope_application::{AppResult, ports::Lookup};
use reqwest::StatusCode;
use serde::Deserialize;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use super::{Log, base_of, now_ms, unexpected, unreachable, wrong_password};
use crate::http;

const NAME: &str = "AdGuard Home";
const PAGE: usize = 500;
/// So that a very busy network cannot keep one reading going forever.
const MOST_PAGES: usize = 10;

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    data: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    time: String,
    client: String,
    #[serde(default)]
    reason: String,
    question: Question,
}

#[derive(Deserialize)]
struct Question {
    name: String,
}

pub struct Adguard {
    client: reqwest::Client,
    url: String,
    username: String,
    password: String,
    /// Time of the newest entry that was read, by the clock of the server.
    newest: Option<OffsetDateTime>,
}

fn time_of(entry: &Entry) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(&entry.time, &Rfc3339).ok()
}

impl Adguard {
    pub async fn connect(url: &str, username: String, password: String) -> AppResult<Self> {
        let client = http::client_without_redirects(&http::tls()?)?;
        let url = format!("{}/control/querylog", base_of(url)?);
        let mut this = Self { client, url, username, password, newest: None };
        // Only what happens from now on counts.
        this.newest = this.page(None, 1).await?.first().and_then(time_of);
        Ok(this)
    }

    async fn page(&self, older_than: Option<&str>, limit: usize) -> AppResult<Vec<Entry>> {
        let limit = limit.to_string();
        let mut query = vec![("limit", limit.as_str())];
        query.extend(older_than.map(|time| ("older_than", time)));
        let mut url = reqwest::Url::parse(&self.url).map_err(|error| unexpected(NAME, error))?;
        url.query_pairs_mut().extend_pairs(query);
        let mut request = self.client.get(url);
        if !self.username.is_empty() {
            request = request.basic_auth(&self.username, Some(&self.password));
        }
        let response = request.send().await.map_err(|error| unreachable(NAME, &error.without_url()))?;
        match response.status() {
            StatusCode::OK => {}
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(wrong_password(NAME)),
            status => return Err(unexpected(NAME, status)),
        }
        let answer: Answer = response.json().await.map_err(|error| unexpected(NAME, error.without_url()))?;
        Ok(answer.data)
    }
}

impl Log for Adguard {
    async fn read(&mut self) -> AppResult<Vec<Lookup>> {
        let mut found = vec![];
        let mut newest = self.newest;
        let mut older_than: Option<String> = None;
        for _ in 0..MOST_PAGES {
            let entries = self.page(older_than.as_deref(), PAGE).await?;
            let length = entries.len();
            let fresh: Vec<_> = entries
                .into_iter()
                .filter_map(|entry| Some((time_of(&entry)?, entry)))
                .filter(|(time, _)| self.newest.is_none_or(|newest| *time > newest))
                .collect();
            newest = newest.max(fresh.first().map(|(time, _)| *time));
            let is_last = fresh.len() < length || length < PAGE;
            older_than = fresh.last().map(|(_, entry)| entry.time.clone());
            found.extend(fresh.into_iter().filter_map(lookup_of));
            if is_last {
                break;
            }
        }
        self.newest = newest;
        found.reverse();
        Ok(found)
    }

    async fn close(self) {}
}

fn lookup_of((time, entry): (OffsetDateTime, Entry)) -> Option<Lookup> {
    // What was blocked was not opened.
    if entry.reason.starts_with("Filtered") {
        return None;
    }
    let client: IpAddr = entry.client.parse().ok()?;
    let at = i64::try_from(time.unix_timestamp_nanos() / 1_000_000).ok()?;
    Some(Lookup { at: at.min(now_ms()), client, name: entry.question.name })
}
