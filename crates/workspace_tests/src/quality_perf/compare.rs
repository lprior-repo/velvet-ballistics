use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use crate::quality_perf::baseline::{self, MeasurementRecord};
use crate::quality_perf::error::{Context, QualityPerfError, Result};
use crate::quality_perf::evidence::{self, EvidenceClaim};
use crate::quality_perf::gate;
use crate::quality_perf::git;
use crate::quality_perf::output;

const KIND: &str = "perf-compare";

#[derive(Debug, Serialize)]
struct MetricComparison {
    metric: String,
    unit: String,
    baseline_value: u64,
    current_value: u64,
    threshold_percent: u64,
    delta_pct: f64,
    regressed: bool,
}

#[derive(Debug, Serialize)]
struct CompareReport {
    kind: String,
    status: String,
    main_ref: String,
    main_commit: String,
    head_commit: String,
    baseline_commit: String,
    claims: usize,
    metrics: Vec<MetricComparison>,
}

pub(crate) fn run(root: &Path, budget: &str, evidence_path: &str) -> Result<serde_yaml::Value> {
    let outcome = gate::run_gate(root, budget, evidence_path).map_err(|reason| {
        output::structured_failure(
            KIND,
            vec![format!("benchmark-policy gate failed: {reason}")],
        )
    })?;
    let text = std::fs::read_to_string(root.join(evidence_path))
        .with_context(|| format!("read benchmark evidence {evidence_path}"))?;
    let claims = evidence::parse_evidence(&text)?;
    let main = git::resolve_main(root).map_err(QualityPerfError::Message)?;
    let head = git::head_commit(root).map_err(QualityPerfError::Message)?;
    let baseline = baseline::load(root)?;
    let failures = cross_check(&baseline, &claims);
    if failures.is_empty() {
        let report = build_report(&baseline, &main, &head, &claims, outcome.claims);
        serde_yaml::to_value(report).map_err(Into::into)
    } else {
        Err(output::structured_failure(KIND, failures))
    }
}

pub(crate) fn cross_check(
    baseline: &baseline::BaselineFile,
    claims: &[EvidenceClaim],
) -> Vec<String> {
    let mut failures = Vec::new();
    let evidence_env = match evidence::consistent_environment(claims) {
        Ok(env) => Some(env),
        Err(msg) => {
            failures.push(msg);
            None
        }
    };
    if let Some(env) = evidence_env
        && env != baseline.environment
    {
        failures.push(String::from(
            "environment mismatch between evidence and baseline",
        ));
    }
    let baseline_by_metric: BTreeMap<String, &MeasurementRecord> = baseline
        .metrics
        .iter()
        .map(|record| (record.metric.clone(), record))
        .collect();
    let evidence_by_metric: BTreeMap<String, &EvidenceClaim> = claims
        .iter()
        .map(|claim| (claim.metric.clone(), claim))
        .collect();
    if baseline_by_metric.len() != baseline.metrics.len() {
        failures.push(String::from("duplicate metric in baseline"));
    }
    if evidence_by_metric.len() != claims.len() {
        failures.push(String::from("duplicate metric in evidence"));
    }
    for (metric, claim) in &evidence_by_metric {
        match baseline_by_metric.get(metric.as_str()) {
            None => failures.push(format!("metric '{metric}' missing from baseline")),
            Some(record) => {
                // Saving promotes the measured result to the new pin. Comparing
                // that very measurement again must still work after a save.
                let promoted =
                    baseline.commit == claim.commit && record.baseline_value == claim.result_value;
                if !promoted && record.baseline_value != claim.baseline_value {
                    failures.push(format!(
                        "metric '{metric}' baseline value mismatch: saved {} vs evidence {}",
                        record.baseline_value, claim.baseline_value
                    ));
                }
                if record.unit != claim.unit {
                    failures.push(format!(
                        "metric '{metric}' unit mismatch: baseline '{}' vs evidence '{}'",
                        record.unit, claim.unit
                    ));
                }
                if record.threshold_percent != claim.threshold_percent {
                    failures.push(format!(
                        "metric '{metric}' threshold mismatch: baseline {} vs evidence {}",
                        record.threshold_percent, claim.threshold_percent
                    ));
                }
                if evidence::result_exceeds_threshold(
                    claim.result_value,
                    record.baseline_value,
                    record.threshold_percent,
                ) {
                    failures.push(format!(
                        "metric '{metric}' regressed: baseline {} result {} threshold {}%",
                        record.baseline_value, claim.result_value, record.threshold_percent
                    ));
                }
            }
        }
    }
    for metric in baseline_by_metric.keys() {
        if !evidence_by_metric.contains_key(metric.as_str()) {
            failures.push(format!(
                "metric '{metric}' in baseline missing from evidence"
            ));
        }
    }
    failures
}

fn build_report(
    baseline: &baseline::BaselineFile,
    main: &git::MainRef,
    head: &str,
    claims: &[EvidenceClaim],
    outcome_claims: usize,
) -> CompareReport {
    let baseline_by_metric: BTreeMap<String, &MeasurementRecord> = baseline
        .metrics
        .iter()
        .map(|record| (record.metric.clone(), record))
        .collect();
    let metrics = claims
        .iter()
        .map(|claim| {
            let record = baseline_by_metric.get(claim.metric.as_str());
            let baseline_value = record.map_or(claim.baseline_value, |r| r.baseline_value);
            let threshold_percent = record.map_or(claim.threshold_percent, |r| r.threshold_percent);
            MetricComparison {
                metric: claim.metric.clone(),
                unit: claim.unit.clone(),
                baseline_value,
                current_value: claim.result_value,
                threshold_percent,
                delta_pct: evidence::delta_pct(baseline_value, claim.result_value),
                regressed: evidence::result_exceeds_threshold(
                    claim.result_value,
                    baseline_value,
                    threshold_percent,
                ),
            }
        })
        .collect();
    CompareReport {
        kind: String::from(KIND),
        status: String::from("pass"),
        main_ref: main.name.clone(),
        main_commit: main.commit.clone(),
        head_commit: String::from(head),
        baseline_commit: baseline.commit.clone(),
        claims: outcome_claims,
        metrics,
    }
}
