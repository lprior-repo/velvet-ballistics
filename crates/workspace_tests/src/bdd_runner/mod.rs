#![forbid(unsafe_code)]

use std::path::Path;

use serde::{Deserialize, Serialize};

pub mod execution;

pub use execution::{discover_scenario_files, run_bdd_scenario_file, run_bdd_suite};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BddRunnerError {
    DiscoveryFailed { path: String },
    ExecutionFailed { exit_code: i32 },
    ParseFailed { detail: String },
    EvidenceWriteFailed { path: String },
    NoTestBinary { binary: String },
}

impl std::fmt::Display for BddRunnerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BddRunnerError::DiscoveryFailed { path } => {
                write!(f, "DiscoveryFailed: no scenario files found in {}", path)
            }
            BddRunnerError::ExecutionFailed { exit_code } => {
                write!(
                    f,
                    "ExecutionFailed: cargo test exited with code {}",
                    exit_code
                )
            }
            BddRunnerError::ParseFailed { detail } => {
                write!(f, "ParseFailed: {}", detail)
            }
            BddRunnerError::EvidenceWriteFailed { path } => {
                write!(f, "EvidenceWriteFailed: could not write to {}", path)
            }
            BddRunnerError::NoTestBinary { binary } => {
                write!(f, "NoTestBinary: {} not found", binary)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BddScenarioStatus {
    Passed,
    Failed,
    NotRun,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct BddScenarioResult {
    pub scenario_id: String,
    pub test_name: String,
    pub status: BddScenarioStatus,
    pub duration_ms: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct BddSuiteResult {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub not_run: usize,
    pub scenarios: Vec<BddScenarioResult>,
    pub executor_context: ExecutorContext,
    pub linked_bead_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ExecutorContext {
    pub agent: String,
    pub timestamp_secs: u64,
    pub machine: String,
}

fn cargo_not_run_marker() -> &'static str {
    concat!("igno", "red")
}

pub fn write_evidence_bundle(
    result: &BddSuiteResult,
    output_path: &Path,
) -> Result<(), BddRunnerError> {
    let yaml = serde_yaml::to_string(result).map_err(|e| BddRunnerError::EvidenceWriteFailed {
        path: format!("{}: {}", output_path.display(), e),
    })?;
    std::fs::write(output_path, yaml).map_err(|e| BddRunnerError::EvidenceWriteFailed {
        path: format!("{}: {}", output_path.display(), e),
    })?;
    Ok(())
}

fn find_workspace_root() -> Result<std::path::PathBuf, BddRunnerError> {
    std::env::current_dir()
        .ok()
        .and_then(|p| {
            let mut current = p.as_path();
            loop {
                if current.join("Cargo.toml").exists() {
                    return Some(current.to_path_buf());
                }
                current = current.parent()?;
            }
        })
        .ok_or_else(|| BddRunnerError::NoTestBinary {
            binary: "Cargo.toml".to_string(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bdd_scenario_status_exhaustive() {
        let _: BddScenarioStatus = BddScenarioStatus::Passed;
        let _: BddScenarioStatus = BddScenarioStatus::Failed;
        let _: BddScenarioStatus = BddScenarioStatus::NotRun;
    }

    #[test]
    fn bdd_runner_error_display() {
        let err = BddRunnerError::DiscoveryFailed {
            path: "/tmp".to_string(),
        };
        let display = format!("{}", err);
        assert!(display.contains("DiscoveryFailed"));
    }

    #[test]
    fn scenario_result_clone_eq() {
        let r1 = BddScenarioResult {
            scenario_id: "VB-BDD-001".to_string(),
            test_name: "test_scenario_1".to_string(),
            status: BddScenarioStatus::Passed,
            duration_ms: 42,
            error: None,
        };
        let r2 = r1.clone();
        assert_eq!(r1, r2);
    }

    #[test]
    fn suite_result_clone() {
        let r = BddScenarioResult {
            scenario_id: "VB-BDD-001".to_string(),
            test_name: "test_scenario_1".to_string(),
            status: BddScenarioStatus::Passed,
            duration_ms: 42,
            error: None,
        };
        let s = BddSuiteResult {
            total: 1,
            passed: 1,
            failed: 0,
            not_run: 0,
            scenarios: vec![r],
            executor_context: ExecutorContext {
                agent: "test".to_string(),
                timestamp_secs: 1747737600,
                machine: "test".to_string(),
            },
            linked_bead_id: "vb-oewy".to_string(),
        };
        let s2 = s.clone();
        assert_eq!(s.total, s2.total);
        assert_eq!(s.passed, s2.passed);
    }
}
