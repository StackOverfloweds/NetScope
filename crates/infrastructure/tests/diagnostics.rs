#![allow(clippy::unwrap_used)]

use netscope_application::{diagnostics::DiagnosticRun, ports::DiagnosticRepository};
use netscope_domain::diagnostics::{
    DiagnosticRequest, DiagnosticResult, PingResult, PingSummary, RunStatus, SpeedSource,
};
use netscope_infrastructure::database::{Database, SqliteDiagnosticRepository};

fn run(request: DiagnosticRequest) -> DiagnosticRun {
    let replies_us = vec![Some(1200), None];
    DiagnosticRun {
        id: None,
        request,
        status: RunStatus::Completed,
        started_at: 1,
        finished_at: Some(2),
        result: Some(DiagnosticResult::Ping(PingResult {
            address: [192, 0, 2, 1].into(),
            planned: 2,
            interval_ms: 1000,
            summary: PingSummary::of(&replies_us),
            replies_us,
        })),
        error: None,
    }
}

#[tokio::test]
async fn remembers_runs_without_secrets() {
    let folder = tempfile::tempdir().unwrap();
    let database = Database::open(&folder.path().join("netscope.db")).await.unwrap();
    let repository = SqliteDiagnosticRepository::new(database);
    let ping = run(DiagnosticRequest::Ping { target: "router.example".into(), count: 2, interval_ms: 1000 });
    let id = repository.save(&ping).await.unwrap();
    let own =
        |url: &str| run(DiagnosticRequest::InternetSpeed { source: SpeedSource::Own { url: url.into() } });
    let addresses = [
        "https://user:secret@files.example/big.bin?token=secret#secret",
        r"https:\\user:secret@files.example\big.bin",
        "https:/user:secret@files.example/big.bin",
        "HTTPS://user:a@secret@files.example/big.bin",
    ];
    for url in addresses {
        repository.save(&own(url)).await.unwrap();
    }
    repository.save(&own("https://user:secret@:bad")).await.unwrap();

    let runs = repository.runs().await.unwrap();
    assert_eq!(runs[5], DiagnosticRun { id: Some(id), ..ping });
    for run in &runs[1..5] {
        assert_eq!(run.request, own("https://files.example/big.bin").request);
    }
    assert_eq!(runs[0].request, own("Unknown").request);

    for _ in 0..505 {
        repository.save(&run(DiagnosticRequest::Check)).await.unwrap();
    }
    assert_eq!(repository.runs().await.unwrap().len(), 50);
}
