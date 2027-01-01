use netscope_domain::settings::AppSettings;

use crate::{AppError, AppResult, ErrorCode, ports::SettingsRepository};

pub struct SettingsService<R> {
    repository: R,
}

impl<R: SettingsRepository> SettingsService<R> {
    pub fn new(repository: R) -> Self {
        Self { repository }
    }

    pub async fn get(&self) -> AppResult<AppSettings> {
        Ok(self.repository.load().await?.unwrap_or_default())
    }

    pub async fn update(&self, settings: AppSettings) -> AppResult<AppSettings> {
        if let Some(problem) = settings.monitoring.problem().or_else(|| settings.activity.problem()) {
            return Err(AppError::new(ErrorCode::SettingsRejected, problem));
        }
        self.repository.save(&settings).await?;
        Ok(settings)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::Mutex;

    use netscope_domain::settings::Theme;

    use super::*;

    #[derive(Default)]
    struct InMemory {
        stored: Mutex<Option<AppSettings>>,
        fail_saves: bool,
    }

    impl SettingsRepository for InMemory {
        async fn load(&self) -> AppResult<Option<AppSettings>> {
            Ok(self.stored.lock().unwrap().clone())
        }

        async fn save(&self, settings: &AppSettings) -> AppResult<()> {
            if self.fail_saves {
                return Err(AppError::new(ErrorCode::DatabaseFailure, "disk full"));
            }
            *self.stored.lock().unwrap() = Some(settings.clone());
            Ok(())
        }
    }

    #[tokio::test]
    async fn returns_defaults_before_anything_is_saved() {
        let service = SettingsService::new(InMemory::default());
        assert_eq!(service.get().await.unwrap(), AppSettings::default());
    }

    #[tokio::test]
    async fn returns_what_was_saved() {
        let service = SettingsService::new(InMemory::default());
        let dark = AppSettings { theme: Theme::Dark, ..Default::default() };
        service.update(dark.clone()).await.unwrap();
        assert_eq!(service.get().await.unwrap(), dark);
    }

    #[tokio::test]
    async fn reports_a_failed_save() {
        let service = SettingsService::new(InMemory { fail_saves: true, ..Default::default() });
        let error = service.update(AppSettings::default()).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::DatabaseFailure);
    }
}
