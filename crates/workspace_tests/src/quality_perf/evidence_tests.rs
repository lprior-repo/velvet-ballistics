use crate::quality_perf::error::{Result, bail};
use crate::quality_perf::evidence::{
    Environment, EvidenceClaim, consistent_environment, delta_pct, parse_evidence,
    result_exceeds_threshold,
};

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
        commit: String::from("0123456789abcdef0123456789abcdef01234567"),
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

fn valid_line(metric: &str) -> String {
    format!(
        "{{\"metric\":\"{metric}\",\"unit\":\"ns\",\"baseline_value\":100,\"result_value\":110,\"threshold_percent\":5,\"commit\":\"0123456789abcdef0123456789abcdef01234567\",\"rustc_version\":\"rustc 1.99.0\",\"nightly_date\":\"2026-04-28\",\"cpu_model\":\"test-cpu\",\"cpu_governor\":\"performance\",\"kernel_version\":\"6.12.0\",\"build_profile\":\"release\",\"rustflags\":\"\",\"benchmark_tool_version\":\"1.0.0\"}}"
    )
}

#[test]
fn threshold_boundary_value_is_not_a_regression() -> crate::quality_perf::error::Result<()> {
    velvet_ballistics_workspace_tests::ensure!(!result_exceeds_threshold(105, 100, 5))?;
    Ok(())
}

#[test]
fn threshold_one_past_boundary_is_a_regression() -> crate::quality_perf::error::Result<()> {
    velvet_ballistics_workspace_tests::ensure!(result_exceeds_threshold(106, 100, 5))?;
    Ok(())
}

#[test]
fn equal_to_baseline_is_not_a_regression() -> crate::quality_perf::error::Result<()> {
    velvet_ballistics_workspace_tests::ensure!(!result_exceeds_threshold(100, 100, 5))?;
    Ok(())
}

#[test]
fn improvement_is_not_a_regression() -> crate::quality_perf::error::Result<()> {
    velvet_ballistics_workspace_tests::ensure!(!result_exceeds_threshold(50, 100, 5))?;
    Ok(())
}

#[test]
fn zero_baseline_regresses_on_any_positive_result() -> crate::quality_perf::error::Result<()> {
    velvet_ballistics_workspace_tests::ensure!(result_exceeds_threshold(1, 0, 5))?;
    velvet_ballistics_workspace_tests::ensure!(!result_exceeds_threshold(0, 0, 5))?;
    Ok(())
}

#[test]
fn zero_threshold_regresses_on_any_increase() -> crate::quality_perf::error::Result<()> {
    velvet_ballistics_workspace_tests::ensure!(result_exceeds_threshold(101, 100, 0))?;
    velvet_ballistics_workspace_tests::ensure!(!result_exceeds_threshold(100, 100, 0))?;
    Ok(())
}

#[test]
fn delta_pct_reports_signed_percentage_change() -> crate::quality_perf::error::Result<()> {
    velvet_ballistics_workspace_tests::ensure!((delta_pct(100, 110) - 10.0).abs() < 1e-9)?;
    velvet_ballistics_workspace_tests::ensure!((delta_pct(200, 150) + 25.0).abs() < 1e-9)?;
    velvet_ballistics_workspace_tests::ensure!((delta_pct(100, 100)).abs() < 1e-9)?;
    Ok(())
}

#[test]
fn delta_pct_zero_baseline_is_zero() -> crate::quality_perf::error::Result<()> {
    velvet_ballistics_workspace_tests::try_assert_eq!(delta_pct(0, 50), 0.0)?;
    Ok(())
}

#[test]
fn consistent_environment_accepts_matching_claims() -> crate::quality_perf::error::Result<()> {
    let env = environment();
    let claims = vec![claim("a", 100, &env), claim("b", 200, &env)];
    let observed = consistent_environment(&claims);
    velvet_ballistics_workspace_tests::try_assert_eq!(observed, Ok(env))?;
    Ok(())
}

#[test]
fn consistent_environment_rejects_a_single_differing_field() -> Result<()> {
    let env = environment();
    let mut other = environment();
    other.rustc_version = String::from("rustc 0.0.0");
    let claims = vec![claim("a", 100, &env), claim("b", 200, &other)];
    let observed = consistent_environment(&claims);
    if observed.is_ok() {
        bail!("expected inconsistent environment to be rejected");
    }
    Ok(())
}

#[test]
fn consistent_environment_rejects_empty_claims() -> Result<()> {
    if consistent_environment(&[]).is_ok() {
        bail!("expected empty claims to be rejected");
    }
    Ok(())
}

#[test]
fn parse_evidence_decodes_lines_and_skips_blanks() -> crate::quality_perf::error::Result<()> {
    let text = format!("\n{}\n\n{}\n", valid_line("a"), valid_line("b"));
    let claims = match parse_evidence(&text) {
        Ok(claims) => claims,
        Err(error) => bail!("unexpected parse error: {error}"),
    };
    velvet_ballistics_workspace_tests::try_assert_eq!(claims.len(), 2)?;
    let metrics: Vec<&str> = claims.iter().map(|claim| claim.metric.as_str()).collect();
    velvet_ballistics_workspace_tests::try_assert_eq!(metrics, vec!["a", "b"])?;
    let results: Vec<u64> = claims.iter().map(|claim| claim.result_value).collect();
    velvet_ballistics_workspace_tests::try_assert_eq!(results, vec![110, 110])?;
    Ok(())
}

#[test]
fn parse_evidence_rejects_malformed_line() -> Result<()> {
    let text = format!("{}\n{{not json}}\n", valid_line("a"));
    if parse_evidence(&text).is_ok() {
        bail!("expected malformed evidence line to be rejected");
    }
    Ok(())
}

#[test]
fn parse_evidence_rejects_missing_required_field() -> Result<()> {
    let text = String::from("{\"metric\":\"a\"}");
    if parse_evidence(&text).is_ok() {
        bail!("expected claim missing required fields to be rejected");
    }
    Ok(())
}
