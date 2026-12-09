//! Structured application errors shared by every IPC command.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    ValidationError,
    NotFound,
    PermissionDenied,
    IoError,
    ProcessError,
    NetworkError,
    DatabaseError,
    IntegrationError,
    UnsupportedCapability,
    UpdateError,
}

/// Error returned to the frontend: `message` is user-facing,
/// `details` is diagnostic and only exposed in debug builds.
#[derive(Debug, thiserror::Error, Serialize)]
#[error("{code:?}: {message}")]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), details: None }
    }

    pub fn with_details(mut self, details: impl ToString) -> Self {
        let details = details.to_string();
        tracing::debug!(code = ?self.code, %details, "error details");
        if cfg!(debug_assertions) {
            self.details = Some(details);
        }
        self
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::ValidationError, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message)
    }

    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::UnsupportedCapability, message)
    }

    pub fn process(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::ProcessError, message)
    }

    pub fn update(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::UpdateError, message)
    }

    pub fn integration(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::IntegrationError, message)
    }
}

impl From<reqwest::Error> for AppError {
    fn from(e: reqwest::Error) -> Self {
        tracing::warn!(error = %e, "network error");
        Self::new(ErrorCode::NetworkError, "Network request failed").with_details(e)
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        Self::new(ErrorCode::IoError, "Invalid data format").with_details(e)
    }
}

impl From<tauri::Error> for AppError {
    fn from(e: tauri::Error) -> Self {
        Self::new(ErrorCode::IoError, "Application error").with_details(e)
    }
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        tracing::error!(error = %e, "database error");
        match e {
            sqlx::Error::RowNotFound => Self::not_found("Record not found"),
            other => Self::new(ErrorCode::DatabaseError, "Database operation failed").with_details(other),
        }
    }
}

impl From<sqlx::migrate::MigrateError> for AppError {
    fn from(e: sqlx::migrate::MigrateError) -> Self {
        tracing::error!(error = %e, "migration error");
        Self::new(ErrorCode::DatabaseError, "Database migration failed").with_details(e)
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        let code = match e.kind() {
            std::io::ErrorKind::NotFound => ErrorCode::NotFound,
            std::io::ErrorKind::PermissionDenied => ErrorCode::PermissionDenied,
            _ => ErrorCode::IoError,
        };
        Self::new(code, "File system operation failed").with_details(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_code_in_screaming_snake_case() {
        let json = serde_json::to_value(AppError::validation("bad")).unwrap();
        assert_eq!(json["code"], "VALIDATION_ERROR");
        assert_eq!(json["message"], "bad");
    }

    #[test]
    fn maps_io_not_found() {
        let err: AppError = std::io::Error::from(std::io::ErrorKind::NotFound).into();
        assert_eq!(err.code, ErrorCode::NotFound);
    }
}
