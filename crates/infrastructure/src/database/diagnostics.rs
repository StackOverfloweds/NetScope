use netscope_application::{
    AppError, AppResult, ErrorCode, diagnostics::DiagnosticRun, ports::DiagnosticRepository,
};
use netscope_domain::diagnostics::{DiagnosticRequest, DiagnosticResult, SpeedSource};

use super::{Database, failure};

const MOST_SHOWN: i64 = 50;
const MOST_KEPT: i64 = 500;

pub struct SqliteDiagnosticRepository {
    database: Database,
}

impl SqliteDiagnosticRepository {
    pub fn new(database: Database) -> Self {
        Self { database }
    }
}

/// The kind and target columns.
fn describe(request: &DiagnosticRequest) -> (&'static str, &str) {
    match request {
        DiagnosticRequest::Check => ("health", ""),
        DiagnosticRequest::Ping { target, .. } => ("ping", target),
        DiagnosticRequest::Traceroute { target } => ("traceroute", target),
        DiagnosticRequest::Dns { name } => ("dns", name),
        DiagnosticRequest::InternetSpeed { .. } => ("internet_speed", ""),
        DiagnosticRequest::LanSpeed { target, .. } => ("lan_iperf3", target),
    }
}

/// Addresses of own servers can contain a password or token, which does not belong in the database.
fn without_secrets(run: &DiagnosticRun) -> DiagnosticRun {
    let mut run = run.clone();
    if let DiagnosticRequest::InternetSpeed { source: SpeedSource::Own { url } } = &mut run.request {
        let end = url.find(['?', '#']).unwrap_or(url.len());
        url.truncate(end);
        if let Some((scheme, rest)) = url.split_once("://") {
            let host = rest.split('/').next().unwrap_or(rest);
            if let Some((_, host)) = host.rsplit_once('@') {
                let path = rest.find('/').map_or("", |start| &rest[start..]);
                *url = format!("{scheme}://{host}{path}");
            }
        }
    }
    run
}

impl DiagnosticRepository for SqliteDiagnosticRepository {
    async fn save(&self, run: &DiagnosticRun) -> AppResult<i64> {
        let run = without_secrets(run);
        let (kind, target) = describe(&run.request);
        let provider = match &run.result {
            Some(DiagnosticResult::InternetSpeed(speed)) => Some(speed.provider.as_str()),
            Some(DiagnosticResult::LanSpeed(lan)) => Some(lan.tool.as_str()),
            _ => None,
        };
        let json = serde_json::to_string(&run)
            .map_err(|error| AppError::new(ErrorCode::Internal, error.to_string()))?;
        let id = sqlx::query_scalar(
            "INSERT INTO diagnostic_runs (kind, target, provider, result_json, started_at, finished_at)
             VALUES (?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(kind)
        .bind(target)
        .bind(provider)
        .bind(json)
        .bind(run.started_at)
        .bind(run.finished_at)
        .fetch_one(self.database.pool())
        .await
        .map_err(failure)?;
        sqlx::query("DELETE FROM diagnostic_runs WHERE id <= ? - ?")
            .bind(id)
            .bind(MOST_KEPT)
            .execute(self.database.pool())
            .await
            .map_err(failure)?;
        Ok(id)
    }

    async fn runs(&self) -> AppResult<Vec<DiagnosticRun>> {
        let rows: Vec<(i64, String)> =
            sqlx::query_as("SELECT id, result_json FROM diagnostic_runs ORDER BY id DESC LIMIT ?")
                .bind(MOST_SHOWN)
                .fetch_all(self.database.pool())
                .await
                .map_err(failure)?;
        // Results of a newer version are left out instead of failing the whole list.
        Ok(rows
            .into_iter()
            .filter_map(|(id, json)| {
                let run: DiagnosticRun = serde_json::from_str(&json).ok()?;
                Some(DiagnosticRun { id: Some(id), ..run })
            })
            .collect())
    }
}
