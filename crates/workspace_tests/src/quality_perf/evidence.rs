//! Evidence claim decoding for cross-checking and reporting.
//!
//! `quality-perf` reads the same `evidence/benchmark-evidence.jsonl` the
//! `benchmark-policy` gate validates. Only the fields needed for the main
//! cross-check and the report are decoded; the gate remains the authority on
//! schema completeness and budget conformance.

use serde::{Deserialize, Serialize};

use crate::quality_perf::error::{Context, Result};

/// The eight environment-identity fields that must agree across evidence lines
/// and match the saved baseline for a comparison to be meaningful.
pub(crate) const ENV_FIELD_COUNT: usize = 8;

/// Machine / toolchain fingerprint captured from the evidence environment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Environment {
    pub(crate) rustc_version: String,
    pub(crate) nightly_date: String,
    pub(crate) cpu_model: String,
    pub(crate) cpu_governor: String,
    pub(crate) kernel_version: String,
    pub(crate) build_profile: String,
    pub(crate) rustflags: String,
    pub(crate) benchmark_tool_version: String,
}

/// One decoded benchmark evidence claim.
#[derive(Debug, Deserialize)]
pub(crate) struct EvidenceClaim {
    pub(crate) metric: String,
    pub(crate) unit: String,
    pub(crate) baseline_value: u64,
    pub(crate) result_value: u64,
    pub(crate) threshold_percent: u64,
    pub(crate) commit: String,
    pub(crate) rustc_version: String,
    pub(crate) nightly_date: String,
    pub(crate) cpu_model: String,
    pub(crate) cpu_governor: String,
    pub(crate) kernel_version: String,
    pub(crate) build_profile: String,
    pub(crate) rustflags: String,
    pub(crate) benchmark_tool_version: String,
    #[serde(default)]
    pub(crate) delta_pct: Option<f64>,
}

impl EvidenceClaim {
    /// The environment fingerprint of this claim.
    pub(crate) fn environment(&self) -> Environment {
        Environment {
            rustc_version: self.rustc_version.clone(),
            nightly_date: self.nightly_date.clone(),
            cpu_model: self.cpu_model.clone(),
            cpu_governor: self.cpu_governor.clone(),
            kernel_version: self.kernel_version.clone(),
            build_profile: self.build_profile.clone(),
            rustflags: self.rustflags.clone(),
            benchmark_tool_version: self.benchmark_tool_version.clone(),
        }
    }
}

/// Return the shared environment fingerprint of `claims`, or an error naming the
/// first metric that disagrees when the evidence environment is inconsistent.
pub(crate) fn consistent_environment(
    claims: &[EvidenceClaim],
) -> std::result::Result<Environment, String> {
    let Some(first) = claims.first() else {
        return Err(String::from(
            "benchmark evidence contains no claims",
        ));
    };
    let expected = first.environment();
    for claim in claims.iter().skip(1) {
        if claim.environment() != expected {
            return Err(format!(
                "benchmark evidence environment is inconsistent: metric '{}' disagrees with metric '{}'",
                claim.metric, first.metric
            ));
        }
    }
    Ok(expected)
}

/// Regression test mirroring `benchmark-policy` claim validation exactly: the
/// result must exceed `baseline + baseline * threshold_percent / 100`.
pub(crate) fn result_exceeds_threshold(
    result: u64,
    baseline: u64,
    threshold_percent: u64,
) -> bool {
    let baseline = u128::from(baseline);
    let result = u128::from(result);
    let threshold_delta = baseline.saturating_mul(u128::from(threshold_percent)) / 100;
    result > baseline.saturating_add(threshold_delta)
}

/// Percentage change of `current` against `baseline`; `0.0` when baseline is 0.
pub(crate) fn delta_pct(baseline: u64, current: u64) -> f64 {
    if baseline == 0 {
        return 0.0;
    }
    let base = f64::from(baseline);
    let cur = f64::from(current);
    ((cur - base) / base) * 100.0
}

/// Decode every non-empty JSONL line into an evidence claim.
pub(crate) fn parse_evidence(text: &str) -> Result<Vec<EvidenceClaim>> {
    let mut claims = Vec::new();
    for (line_index, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let line_number = line_index.saturating_add(1);
        let claim: EvidenceClaim = serde_json::from_str(line)
            .with_context(|| format!("parse benchmark evidence line {line_number}"))?;
        claims.push(claim);
    }
    Ok(claims)
}