use serde::{Deserialize, Serialize};
use specta::Type;

pub type AppResult<T> = Result<T, AppError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    DatabaseUnavailable,
    DatabaseFailure,
    SettingsRejected,
    NetworkProbeFailed,
    ScanRejected,
    /// The same request may be sent again with the large range confirmed.
    ScanNeedsConfirmation,
    TopologyRejected,
    DiagnosticRejected,
    DiagnosticFailed,
    ActivityRejected,
    ActivityFailed,
    CredentialsUnavailable,
    ExportFailed,
    NotFound,
    Internal,
}

/// The single error shape sent to the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, thiserror::Error)]
#[error("{message}")]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
    /// What the user can do about it, when there is something to do.
    pub remediation: Option<String>,
}

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), remediation: None }
    }

    #[must_use]
    pub fn with_remediation(mut self, remediation: impl Into<String>) -> Self {
        self.remediation = Some(remediation.into());
        self
    }
}
