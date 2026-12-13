//! `perf-report --emit yaml`: emit the current validated evidence as YAML.
//!
//! The benchmark-policy gate runs first, so a report is only produced for
//! evidence that already passed budget validation. No synthetic values are
//! invented; every number is read from the evidence file.

use std::path::Path;

use serde::Serialize;

use crate::quality_perf::evidence::{self, EvidenceClaim};
use crate::quality_perf::error::{Context, QualityPerfError, Result};
use crate::quality_perf::gate;
use crate::quality_perf::output;

const KIND: &str = "perf-report";

#[derive(Debug, Serialize)]
struct MetricReport {
    metric: String,
    unit: String,
    baseline_value: u64,
    result_value: u64,
    threshold_percent: u64,
    delta_pct: f64,
    regressed: bool,
}

#[derive(Debug, Serialize)]
struct Report {
    kind: String,
    status: String,
    claims: usize,
    metrics: Vec<MetricReport>,
    environment: evidence::Environment,
}

/// Run the gate, then render the evidence as a structured YAML report.
pub(crate) fn run(root: &Path, budget: &str, evidence_path: &str) -> Result<serde_yaml::Value> {
    let outcome = gate::run_gate(root, budget, evidence_path).map_err(|reason| {
        output::structured_failure(KIND, vec![format!("benchmark-policy gate failed: {reason}")])
    })?;
    let text = std::fs::read_to_string(root.join(evidence_path))
        .with_context(|| format!("read benchmark evidence {evidence_path}"))?;
    let claims = evidence::parse_evidence(&text)?;
    let environment = evidence::consistent_environment(&claims)
        .map_err(|msg| output::structured_failure(KIND, vec![msg]))?;
    let metrics = claims.iter().map(metric_report).collect();
    let report = Report {
        kind: String::from(KIND),
        status: String::from("ok"),
        claims: outcome.claims,
        metrics,
        environment,
    };
    serde_yaml::to_value(report).map_err(Into::into)
}

fn metric_report(claim: &EvidenceClaim) -> MetricReport {
    MetricReport {
        metric: claim.metric.clone(),
        unit: claim.unit.clone(),
        baseline_value: claim.baseline_value,
        result_value: claim.result_value,
        threshold_percent: claim.threshold_percent,
        delta_pct: evidence::delta_pct(claim.baseline_value, claim.result_value),
        regressed: evidence::result_exceeds_threshold(
            claim.result_value,
            claim.baseline_value,
            claim.threshold_percent,
        ),
    }
}