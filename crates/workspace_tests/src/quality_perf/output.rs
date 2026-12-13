//! Structured report helpers for the `quality-perf` CLI.
//!
//! Failures are surfaced as YAML on stdout so the tool fails closed with a
//! machine-readable reason list instead of a bare non-zero exit.

use serde::Serialize;

use crate::quality_perf::error::QualityPerfError;

/// A structured failure report rendered as YAML on stdout.
#[derive(Debug, Serialize)]
pub(crate) struct FailureReport {
    pub(crate) kind: String,
    pub(crate) status: String,
    pub(crate) reasons: Vec<String>,
}

impl FailureReport {
    pub(crate) fn new(kind: &str, reasons: Vec<String>) -> Self {
        Self {
            kind: String::from(kind),
            status: String::from("fail"),
            reasons,
        }
    }
}

/// Build a `QualityPerfError::Structured` failure carrying `reasons`.
pub(crate) fn structured_failure(kind: &str, reasons: Vec<String>) -> QualityPerfError {
    let report = FailureReport::new(kind, reasons);
    match serde_yaml::to_value(&report) {
        Ok(value) => QualityPerfError::Structured(value),
        Err(e) => QualityPerfError::Message(format!("serialize failure report: {e}")),
    }
}