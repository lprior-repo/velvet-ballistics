use crate::quality_perf::baseline::build_baseline;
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

fn claim(metric: &str, result: u64, env: &Environment) -> EvidenceClaim {
    EvidenceClaim {
        metric: String::from(metric),
        unit: String::from("ns"),
        baseline_value: 100,
        result_value: result,
        threshold_percent: 5,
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

#[test]
fn build_baseline_captures_result_values_and_environment() -> crate::quality_perf::error::Result<()>
{
    let env = environment();
    let claims = vec![claim("a", 110, &env), claim("b", 220, &env)];
    let baseline = match build_baseline(&claims, COMMIT) {
        Ok(baseline) => baseline,
        Err(error) => bail!("expected baseline: {error}"),
    };
    velvet_ballistics_workspace_tests::try_assert_eq!(baseline.kind, "benchmark-baseline")?;
    velvet_ballistics_workspace_tests::try_assert_eq!(baseline.schema, 1)?;
    velvet_ballistics_workspace_tests::try_assert_eq!(baseline.commit, COMMIT)?;
    velvet_ballistics_workspace_tests::try_assert_eq!(baseline.environment, env)?;
    velvet_ballistics_workspace_tests::try_assert_eq!(baseline.metrics.len(), 2)?;
    let values: Vec<u64> = baseline.metrics.iter().map(|m| m.baseline_value).collect();
    velvet_ballistics_workspace_tests::try_assert_eq!(values, vec![110, 220])?;
    let thresholds: Vec<u64> = baseline
        .metrics
        .iter()
        .map(|m| m.threshold_percent)
        .collect();
    velvet_ballistics_workspace_tests::try_assert_eq!(thresholds, vec![5, 5])?;
    Ok(())
}

#[test]
fn build_baseline_rejects_inconsistent_environment() -> Result<()> {
    let env = environment();
    let mut other = environment();
    other.cpu_model = String::from("other-cpu");
    let claims = vec![claim("a", 100, &env), claim("b", 200, &other)];
    if build_baseline(&claims, COMMIT).is_ok() {
        bail!("expected inconsistent environment to be rejected");
    }
    Ok(())
}

#[test]
fn build_baseline_rejects_empty_claims() -> Result<()> {
    if build_baseline(&[], COMMIT).is_ok() {
        bail!("expected empty claims to be rejected");
    }
    Ok(())
}
