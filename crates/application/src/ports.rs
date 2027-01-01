use std::future::Future;

use netscope_domain::settings::AppSettings;

use crate::AppResult;

pub trait SettingsRepository: Send + Sync {
    /// Returns `None` when nothing has been saved yet.
    fn load(&self) -> impl Future<Output = AppResult<Option<AppSettings>>> + Send;
    fn save(&self, settings: &AppSettings) -> impl Future<Output = AppResult<()>> + Send;
}
