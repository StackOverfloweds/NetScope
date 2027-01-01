//! Secrets in the Windows Credential Manager or the Secret Service.

use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use keyring::{Entry, Error};
use netscope_application::{AppError, AppResult, ErrorCode, ports::CredentialStore};
use tokio::{
    task::{JoinHandle, spawn_blocking},
    time::timeout,
};

const SERVICE: &str = "io.github.stackoverfloweds.netscope";
/// The desktop may first ask the user to unlock the storage.
const ANSWER_WITHIN: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct OsCredentialStore {
    /// Secrets that the OS could not take. They are gone when NetScope closes.
    session: Mutex<HashMap<String, String>>,
}

impl OsCredentialStore {
    fn session(&self) -> MutexGuard<'_, HashMap<String, String>> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The storage is asked on its own thread, because it may wait for the user.
fn ask<T: Send + 'static>(
    reference: &str,
    question: impl FnOnce(&Entry) -> keyring::Result<T> + Send + 'static,
) -> JoinHandle<keyring::Result<T>> {
    let reference = reference.to_owned();
    spawn_blocking(move || question(&Entry::new(SERVICE, &reference)?))
}

async fn answer<T>(question: JoinHandle<keyring::Result<T>>) -> keyring::Result<T> {
    match timeout(ANSWER_WITHIN, question).await {
        Ok(Ok(result)) => result,
        _ => Err(Error::NoDefaultStore),
    }
}

impl CredentialStore for OsCredentialStore {
    async fn save(&self, reference: &str, secret: &str) -> AppResult<bool> {
        let for_os = secret.to_owned();
        let mut write = ask(reference, move |entry| entry.set_password(&for_os));
        match timeout(ANSWER_WITHIN, &mut write).await {
            Ok(Ok(Ok(()))) => return Ok(true),
            Ok(Ok(Err(error))) => tracing::warn!(%error, "the credential storage is not available"),
            Ok(Err(error)) => tracing::warn!(%error, "the credential storage failed"),
            Err(_) => {
                tracing::warn!("the credential storage did not answer");
                // The user is told that the password is not kept, so a late write is taken back.
                let reference = reference.to_owned();
                tokio::spawn(async move {
                    if matches!(write.await, Ok(Ok(()))) {
                        answer(ask(&reference, Entry::delete_credential)).await.ok();
                    }
                });
            }
        }
        self.session().insert(reference.to_owned(), secret.to_owned());
        Ok(false)
    }

    async fn load(&self, reference: &str) -> AppResult<Option<String>> {
        let remembered = self.session().get(reference).cloned();
        if remembered.is_some() {
            return Ok(remembered);
        }
        match answer(ask(reference, Entry::get_password)).await {
            Ok(secret) => Ok(Some(secret)),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => {
                tracing::warn!(%error, "a saved password could not be read");
                Err(AppError::new(ErrorCode::CredentialsUnavailable, "Saved passwords could not be read")
                    .with_remediation("Unlock the password storage of your desktop, and try again."))
            }
        }
    }

    async fn delete(&self, reference: &str) -> AppResult<()> {
        let was_in_session = self.session().remove(reference).is_some();
        match answer(ask(reference, Entry::delete_credential)).await {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            // It was never written there.
            Err(_) if was_in_session => Ok(()),
            Err(error) => {
                tracing::warn!(%error, "a saved password could not be deleted");
                Err(AppError::new(
                    ErrorCode::CredentialsUnavailable,
                    "The profile is deleted, but its password is still in the password storage",
                )
                .with_remediation(format!("Delete the entry \"{SERVICE}\" there yourself.")))
            }
        }
    }
}
