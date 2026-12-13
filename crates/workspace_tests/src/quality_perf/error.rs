//! Error taxonomy for the `quality-perf` CLI.
//!
//! Three outcomes are distinguished so the process can fail closed with the
//! right channel and exit status:
//!
//! * [`QualityPerfError::Usage`] — bad arguments; plain text on stderr, exit 2.
//! * [`QualityPerfError::Message`] — unexpected internal failure; plain text on
//!   stderr, exit 1.
//! * [`QualityPerfError::Structured`] — a policy or cross-check failure that
//!   carries a structured YAML report on stdout, exit 1.

use std::fmt::Display;
use thiserror::Error;

#[derive(Debug, Error)]
pub(crate) enum QualityPerfError {
    /// Usage error rendered as plain text on stderr (exit 2).
    #[error("{0}")]
    Usage(String),
    /// Unexpected internal error rendered as plain text on stderr (exit 1).
    #[error("{0}")]
    Message(String),
    /// Structured failure report rendered as YAML on stdout (exit 1).
    #[error("structured failure report")]
    Structured(serde_yaml::Value),
}

pub(crate) type Result<T, E = QualityPerfError> = std::result::Result<T, E>;

/// Build a [`QualityPerfError::Message`] from a format string.
macro_rules! bail {
    ($($arg:tt)*) => {{
        return Err($crate::quality_perf::error::QualityPerfError::Message(format!(
            $($arg)*
        )));
    }};
}
pub(crate) use bail;

/// Attach context to a fallible result, mirroring the `benchmark_policy` style.
pub(crate) trait Context<T> {
    /// Prefix any error with `msg`.
    fn context(self, msg: &str) -> Result<T>;
    /// Prefix any error with a lazily-formatted message.
    fn with_context<F>(self, f: F) -> Result<T>
    where
        F: FnOnce() -> String;
}

impl<T, E: Display> Context<T> for std::result::Result<T, E> {
    fn context(self, msg: &str) -> Result<T> {
        self.map_err(|e| QualityPerfError::Message(format!("{msg}: {e}")))
    }

    fn with_context<F>(self, f: F) -> Result<T>
    where
        F: FnOnce() -> String,
    {
        self.map_err(|e| {
            QualityPerfError::Message(format!("{}: {e}", f()))
        })
    }
}

impl<T> Context<T> for Option<T> {
    fn context(self, msg: &str) -> Result<T> {
        self.ok_or_else(|| QualityPerfError::Message(msg.to_string()))
    }

    fn with_context<F>(self, f: F) -> Result<T>
    where
        F: FnOnce() -> String,
    {
        self.ok_or_else(|| QualityPerfError::Message(f()))
    }
}

impl From<std::io::Error> for QualityPerfError {
    fn from(e: std::io::Error) -> Self {
        QualityPerfError::Message(e.to_string())
    }
}

impl From<serde_json::Error> for QualityPerfError {
    fn from(e: serde_json::Error) -> Self {
        QualityPerfError::Message(e.to_string())
    }
}

impl From<serde_yaml::Error> for QualityPerfError {
    fn from(e: serde_yaml::Error) -> Self {
        QualityPerfError::Message(e.to_string())
    }
}

impl From<std::ffi::IntoStringError> for QualityPerfError {
    fn from(_: std::ffi::IntoStringError) -> Self {
        QualityPerfError::Usage(String::from(
            "error: arguments must be valid UTF-8\n\nFor more information, try '--help'.\n",
        ))
    }
}