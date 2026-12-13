use serde::{Deserialize, Serialize};

use crate::quality_perf::error::{Context, Result};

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

pub(crate) fn consistent_environment(
    claims: &[EvidenceClaim],
) -> std::result::Result<Environment, String> {
    let Some(first) = claims.first() else {
        return Err(String::from("benchmark evidence contains no claims"));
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

pub(crate) fn result_exceeds_threshold(result: u64, baseline: u64, threshold_percent: u64) -> bool {
    let baseline = u128::from(baseline);
    let result = u128::from(result);
    let threshold_delta = baseline.saturating_mul(u128::from(threshold_percent)) / 100;
    result > baseline.saturating_add(threshold_delta)
}

pub(crate) fn delta_pct(baseline: u64, current: u64) -> f64 {
    if baseline == 0 {
        return 0.0;
    }
    let base = serde_json::Number::from(baseline)
        .as_f64()
        .unwrap_or_default();
    let cur = serde_json::Number::from(current)
        .as_f64()
        .unwrap_or_default();
    ((cur - base) / base) * 100.0
}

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
