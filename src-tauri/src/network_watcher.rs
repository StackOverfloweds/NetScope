use std::time::Duration;

use tauri::{AppHandle, Manager, async_runtime};
use tauri_specta::Event;
use tokio::time::{MissedTickBehavior, interval};

use crate::{events::NetworkChanged, state::AppState};

const INTERVAL: Duration = Duration::from_secs(3);

/// Polls the OS and tells the UI about changes. One reading takes a few milliseconds, and polling
/// behaves the same on every OS.
pub fn start(app: AppHandle) {
    async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let Ok(services) = state.services() else { return };
        let mut ticks = interval(INTERVAL);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut previous = None;
        let mut failing = false;
        loop {
            ticks.tick().await;
            match services.network_snapshot().await {
                Ok(snapshot) => {
                    failing = false;
                    if previous.as_ref() != Some(&snapshot) {
                        if let Err(error) = NetworkChanged(snapshot.clone()).emit(&app) {
                            tracing::warn!(%error, "network change could not be sent to the UI");
                        }
                        previous = Some(snapshot);
                    }
                }
                // Logged once per outage, not every few seconds.
                Err(error) if !failing => {
                    failing = true;
                    tracing::error!(%error, "network state could not be read");
                }
                Err(_) => {}
            }
        }
    });
}
