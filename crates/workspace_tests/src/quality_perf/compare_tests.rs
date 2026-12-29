use crate::quality_perf::baseline::{BaselineFile, MeasurementRecord};
use crate::quality_perf::compare::cross_check;
use crate::quality_perf::error::{Result, bail};
use crate::quality_perf::evidence::{Environment, EvidenceClaim};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

fn environment() -> Environment {
    Environment {
        rustc_version: String::from("rustc 1.99.0"),
        nightly_date: String::from("2026-04-28"),
        cpu_model: String::from("test-cpu"),
        cpu_governor: String::from("performance"),
        kernel_version: String::from("6.12.0"),
        build_profile: String::from("release"),
        rustflags: String::new(),
        benchmark_tool_version: String::from("1.0.0"),
    }
}

fn claim(
    metric: &str,
    unit: &str,
    result: u64,
    threshold: u64,
    env: &Environment,
) -> EvidenceClaim {
    EvidenceClaim {
        metric: String::from(metric),
        unit: String::from(unit),
        baseline_value: 100,
        result_value: result,
        threshold_percent: threshold,
        commit: String::from(COMMIT),
        rustc_version: env.rustc_version.clone(),
        nightly_date: env.nightly_date.clone(),
        cpu_model: env.cpu_model.clone(),
        cpu_governor: env.cpu_governor.clone(),
        kernel_version: env.kernel_version.clone(),
        build_profile: env.build_profile.clone(),
        rustflags: env.rustflags.clone(),
        benchmark_tool_version: env.benchmark_tool_version.clone(),
        delta_pct: None,
    }
}

fn record(metric: &str, unit: &str, value: u64, threshold: u64) -> MeasurementRecord {
    MeasurementRecord {
        metric: String::from(metric),
        unit: String::from(unit),
        baseline_value: value,
        threshold_percent: threshold,
    }
}

fn base(commit: &str, env: &Environment, metrics: Vec<MeasurementRecord>) -> BaselineFile {
    BaselineFile {
        kind: String::from("benchmark-baseline"),
        schema: 1,
        commit: String::from(commit),
        saved_at_unix_seconds: 0,
        environment: env.clone(),
        metrics,
    }
}

fn require_failure(failures: &[String], needle: &str) -> Result<()> {
    if !failures.iter().any(|failure| failure.contains(needle)) {
        bail!("expected failure containing '{needle}', got {failures:?}");
    }
    Ok(())
}

#[test]
fn matching_baseline_and_evidence_produce_no_failures() -> Result<()> {
    let env = environment();
    let claims = vec![claim("a", "ns", 100, 5, &env)];
    let base = base(COMMIT, &env, vec![record("a", "ns", 100, 5)]);
    let failures = cross_check(&base, &claims);
    if !failures.is_empty() {
        bail!("expected no failures, got {failures:?}");
    }
    Ok(())
}

#[test]
fn pinned_baseline_commit_does_not_require_current_main() -> Result<()> {
    let env = environment();
    let claims = vec![claim("a", "ns", 100, 5, &env)];
    let base = base(
        "fedcba9876543210fedcba9876543210fedcba98",
        &env,
        vec![record("a", "ns", 100, 5)],
    );
    let failures = cross_check(&base, &claims);
    if !failures.is_empty() {
        bail!("expected pinned baseline to be accepted, got {failures:?}");
    }
    Ok(())
}

#[test]
fn environment_mismatch_is_reported() -> Result<()> {
    let env = environment();
    let mut other = environment();
    other.rustc_version = String::from("rustc 0.0.0");
    let claims = vec![claim("a", "ns", 100, 5, &env)];
    let base = base(COMMIT, &other, vec![record("a", "ns", 100, 5)]);
    let failures = cross_check(&base, &claims);
    require_failure(&failures, "environment mismatch")
}

#[test]
fn regression_is_reported() -> Result<()> {
    let env = environment();
    let claims = vec![claim("a", "ns", 200, 5, &env)];
    let base = base(COMMIT, &env, vec![record("a", "ns", 100, 5)]);
    let failures = cross_check(&base, &claims);
    require_failure(&failures, "regressed")
}

#[test]
fn metric_missing_from_baseline_is_reported() -> Result<()> {
    let env = environment();
    let claims = vec![claim("a", "ns", 100, 5, &env)];
    let base = base(COMMIT, &env, vec![]);
    let failures = cross_check(&base, &claims);
    require_failure(&failures, "missing from baseline")
}

#[test]
fn metric_missing_from_evidence_is_reported() -> Result<()> {
    let env = environment();
    let claims: Vec<EvidenceClaim> = vec![];
    let base = base(COMMIT, &env, vec![record("a", "ns", 100, 5)]);
    let failures = cross_check(&base, &claims);
    require_failure(&failures, "missing from evidence")
}

#[test]
fn unit_mismatch_is_reported() -> Result<()> {
    let env = environment();
    let claims = vec![claim("a", "ns", 100, 5, &env)];
    let base = base(COMMIT, &env, vec![record("a", "bytes", 100, 5)]);
    let failures = cross_check(&base, &claims);
    require_failure(&failures, "unit mismatch")
}

#[test]
fn threshold_mismatch_is_reported() -> Result<()> {
    let env = environment();
    let claims = vec![claim("a", "ns", 100, 5, &env)];
    let base = base(COMMIT, &env, vec![record("a", "ns", 100, 10)]);
    let failures = cross_check(&base, &claims);
    require_failure(&failures, "threshold mismatch")
}

#[test]
fn inflated_saved_baseline_cannot_override_raw_evidence() -> Result<()> {
    let env = environment();
    let claims = [claim("a", "ns", 101, 5, &env)];
    let baseline = base(COMMIT, &env, vec![record("a", "ns", 200, 5)]);
    require_failure(&cross_check(&baseline, &claims), "baseline value mismatch")
}

#[test]
fn duplicate_saved_metric_cannot_hide_a_forged_value() -> Result<()> {
    let env = environment();
    let claims = [claim("a", "ns", 101, 5, &env)];
    let metrics = vec![record("a", "ns", 200, 5), record("a", "ns", 100, 5)];
    require_failure(
        &cross_check(&base(COMMIT, &env, metrics), &claims),
        "duplicate",
    )
}

#[test]
fn saved_result_is_valid_for_its_own_measurement_only() -> Result<()> {
    let env = environment();
    let claims = [claim("a", "ns", 101, 5, &env)];
    let mut saved = crate::quality_perf::baseline::build_baseline(&claims, COMMIT)?;
    let failures = cross_check(&saved, &claims);
    if !failures.is_empty() {
        bail!("expected saved measurement to match, got {failures:?}");
    }
    saved.commit = String::from("fedcba9876543210fedcba9876543210fedcba98");
    require_failure(&cross_check(&saved, &claims), "baseline value mismatch")
}
