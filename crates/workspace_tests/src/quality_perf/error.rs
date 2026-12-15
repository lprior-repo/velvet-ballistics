use std::fmt::Display;
use thiserror::Error;

#[derive(Debug, Error)]
pub(crate) enum QualityPerfError {
    #[error("{0}")]
    Usage(String),
    #[error("{0}")]
    Message(String),
    #[error("structured failure report")]
    Structured(serde_yaml::Value),
}

pub(crate) type Result<T, E = QualityPerfError> = std::result::Result<T, E>;

#[cfg(test)]
macro_rules! bail {
    ($($arg:tt)*) => {{
        return Err($crate::quality_perf::error::QualityPerfError::Message(format!(
            $($arg)*
        )));
    }};
}
#[cfg(test)]
pub(crate) use bail;

pub(crate) trait Context<T> {
    fn with_context<F>(self, f: F) -> Result<T>
    where
        F: FnOnce() -> String;
}

impl<T, E: Display> Context<T> for std::result::Result<T, E> {
    fn with_context<F>(self, f: F) -> Result<T>
    where
        F: FnOnce() -> String,
    {
        self.map_err(|e| QualityPerfError::Message(format!("{}: {e}", f())))
    }
}

impl<T> Context<T> for Option<T> {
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

#[cfg(test)]
impl From<String> for QualityPerfError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}
