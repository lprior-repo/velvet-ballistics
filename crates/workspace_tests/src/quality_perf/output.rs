use serde::Serialize;

use crate::quality_perf::error::QualityPerfError;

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

pub(crate) fn structured_failure(kind: &str, reasons: Vec<String>) -> QualityPerfError {
    let report = FailureReport::new(kind, reasons);
    match serde_yaml::to_value(&report) {
        Ok(value) => QualityPerfError::Structured(value),
        Err(e) => QualityPerfError::Message(format!("serialize failure report: {e}")),
    }
}
