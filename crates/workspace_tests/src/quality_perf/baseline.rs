//! Main benchmark baseline persistence.
//!
//! The baseline records the validated measurements of the current HEAD as the
//! reference `main` will later be compared against. It is written exactly once:
//! the file is created with `create_new`, so an existing baseline is never
//! overwritten. Loading validates the file shape before it is trusted.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::quality_perf::error::{Context, QualityPerfError, Result};
use crate::quality_perf::evidence::{self, EvidenceClaim, Environment};
use crate::quality_perf::gate;
use crate::quality_perf::git;
use crate::quality_perf::output;

const BASELINE_KIND: &str = "benchmark-baseline";
const ACTION_KIND: &str = "perf-baseline";
const BASELINE_SCHEMA: u32 = 1;
const BASELINE_RELATIVE_PATH: [&str; 3] = ["evidence", "benchmark-baselines", "main.yaml"];

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct BaselineFile {
    pub(crate) kind: String,
    pub(crate) schema: u32,
    pub(crate) commit: String,
    pub(crate) saved_at_unix_seconds: u64,
    pub(crate) environment: Environment,
    pub(crate) metrics: Vec<MeasurementRecord>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct MeasurementRecord {
    pub(crate) metric: String,
    pub(crate) unit: String,
    pub(crate) baseline_value: u64,
    pub(crate) threshold_percent: u64,
}

/// Absolute path of the `main` baseline for `root`.
pub(crate) fn baseline_path(root: &Path) -> PathBuf {
    let mut path = PathBuf::from(root);
    for segment in BASELINE_RELATIVE_PATH {
        path.push(segment);
    }
    path
}

/// Build a baseline from validated evidence claims captured at `commit`.
pub(crate) fn build_baseline(
    claims: &[EvidenceClaim],
    commit: &str,
) -> Result<BaselineFile> {
    let environment =
        evidence::consistent_environment(claims).map_err(QualityPerfError::Message)?;
    let metrics = claims
        .iter()
        .map(|claim| MeasurementRecord {
            metric: claim.metric.clone(),
            unit: claim.unit.clone(),
            baseline_value: claim.result_value,
            threshold_percent: claim.threshold_percent,
        })
        .collect();
    Ok(BaselineFile {
        kind: String::from(BASELINE_KIND),
        schema: BASELINE_SCHEMA,
        commit: String::from(commit),
        saved_at_unix_seconds: now_unix_seconds(),
        environment,
        metrics,
    })
}

/// Persist `baseline` at the `main` baseline path, refusing to overwrite.
pub(crate) fn save(root: &Path, baseline: &BaselineFile) -> Result<PathBuf> {
    let path = baseline_path(root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("create baseline directory {}", parent.display()))?;
    }
    let text = serde_yaml::to_string(baseline)
        .with_context(|| format!("serialize baseline {}", path.display()))?;
    let mut file = match OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(QualityPerfError::Message(format!(
                "baseline already exists at {}; refusing to overwrite (remove it first to re-save)",
                path.display()
            )));
        }
        Err(e) => return Err(e.into()),
    };
    file.write_all(text.as_bytes())
        .with_context(|| format!("write baseline {}", path.display()))?;
    file.sync_all()
        .with_context(|| format!("sync baseline {}", path.display()))?;
    Ok(path)
}

/// Load and validate the `main` baseline for `root`.
pub(crate) fn load(root: &Path) -> Result<BaselineFile> {
    let path = baseline_path(root);
    let text = fs::read_to_string(&path)
        .with_context(|| format!("read baseline {}", path.display()))?;
    let baseline: BaselineFile = serde_yaml::from_str(&text)
        .with_context(|| format!("parse baseline {}", path.display()))?;
    validate_baseline(&baseline)?;
    Ok(baseline)
}

fn validate_baseline(baseline: &BaselineFile) -> Result<()> {
    if baseline.kind != BASELINE_KIND {
        return Err(QualityPerfError::Message(format!(
            "baseline kind '{}' is not '{BASELINE_KIND}'",
            baseline.kind
        )));
    }
    if baseline.schema != BASELINE_SCHEMA {
        return Err(QualityPerfError::Message(format!(
            "unsupported baseline schema {} (expected {BASELINE_SCHEMA})",
            baseline.schema
        )));
    }
    git::validate_commit_format(&baseline.commit, "baseline commit")
        .map_err(QualityPerfError::Message)?;
    if baseline.metrics.is_empty() {
        return Err(QualityPerfError::Message(String::from(
            "baseline contains no metric measurements",
        )));
    }
    Ok(())
}

fn now_unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Serialize)]
struct SaveReport {
    kind: String,
    status: String,
    commit: String,
    path: String,
    claims: usize,
    metrics: usize,
}

/// Validate the evidence at HEAD and persist it as the `main` baseline.
pub(crate) fn run(root: &Path, budget: &str, evidence_path: &str) -> Result<serde_yaml::Value> {
    let outcome = gate::run_gate(root, budget, evidence_path).map_err(|reason| {
        output::structured_failure(ACTION_KIND, vec![format!("benchmark-policy gate failed: {reason}")])
    })?;
    let text = std::fs::read_to_string(root.join(evidence_path))
        .with_context(|| format!("read benchmark evidence {evidence_path}"))?;
    let claims = evidence::parse_evidence(&text)?;
    let commit = git::head_commit(root).map_err(QualityPerfError::Message)?;
    let baseline = build_baseline(&claims, &commit)?;
    let path = save(root, &baseline)?;
    let report = SaveReport {
        kind: String::from(ACTION_KIND),
        status: String::from("saved"),
        commit,
        path: path.display().to_string(),
        claims: outcome.claims,
        metrics: baseline.metrics.len(),
    };
    serde_yaml::to_value(report).map_err(Into::into)
}