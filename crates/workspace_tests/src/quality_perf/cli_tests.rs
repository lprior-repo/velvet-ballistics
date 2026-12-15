use crate::quality_perf::cli::{
    Action, CliAction, Common, DEFAULT_BUDGET, DEFAULT_EVIDENCE, parse_cli,
};
use crate::quality_perf::error::{Result, bail};

fn parse(args: &[&str]) -> Result<CliAction> {
    parse_cli(args.iter().copied())
}

fn run_action(action: Result<CliAction>) -> Result<Common> {
    match action {
        Ok(CliAction::Run(Action::Compare(common))) => Ok(common),
        Ok(CliAction::Run(Action::Report(common))) => Ok(common),
        Ok(CliAction::Run(Action::BaselineSave(common))) => Ok(common),
        Ok(CliAction::Help) => bail!("expected a run action"),
        Err(error) => bail!("expected a run action: {error}"),
    }
}

fn assert_common(common: &Common, root: &str, budget: &str, evidence: &str) {
    assert_eq!(common.root, root);
    assert_eq!(common.budget, budget);
    assert_eq!(common.evidence, evidence);
}

#[test]
fn long_help_flag_returns_help() -> crate::quality_perf::error::Result<()> {
    let action = match parse(&["--help"]) {
        Ok(action) => action,
        Err(error) => bail!("expected help: {error}"),
    };
    velvet_ballistics_workspace_tests::try_assert_eq!(action, CliAction::Help)?;
    Ok(())
}

#[test]
fn short_help_flag_returns_help() -> crate::quality_perf::error::Result<()> {
    let action = match parse(&["-h"]) {
        Ok(action) => action,
        Err(error) => bail!("expected help: {error}"),
    };
    velvet_ballistics_workspace_tests::try_assert_eq!(action, CliAction::Help)?;
    Ok(())
}

#[test]
fn help_inside_subcommand_flag_region_returns_help() -> crate::quality_perf::error::Result<()> {
    let action = match parse(&["perf-compare", "--against", "main", "--help"]) {
        Ok(action) => action,
        Err(error) => bail!("expected help: {error}"),
    };
    velvet_ballistics_workspace_tests::try_assert_eq!(action, CliAction::Help)?;
    Ok(())
}

#[test]
fn compare_against_main_uses_defaults() -> Result<()> {
    let common = run_action(parse(&["perf-compare", "--against", "main"]))?;
    assert_common(&common, ".", DEFAULT_BUDGET, DEFAULT_EVIDENCE);
    Ok(())
}

#[test]
fn compare_accepts_positional_root() -> Result<()> {
    let common = run_action(parse(&["perf-compare", "--against", "main", "/tmp/root"]))?;
    assert_common(&common, "/tmp/root", DEFAULT_BUDGET, DEFAULT_EVIDENCE);
    Ok(())
}

#[test]
fn compare_requires_against_flag() -> crate::quality_perf::error::Result<()> {
    let error = match parse(&["perf-compare"]) {
        Ok(_) => bail!("expected missing --against to be rejected"),
        Err(error) => error,
    };
    velvet_ballistics_workspace_tests::ensure!(error.to_string().contains("--against"))?;
    Ok(())
}

#[test]
fn compare_rejects_non_main_against_value() -> crate::quality_perf::error::Result<()> {
    let error = match parse(&["perf-compare", "--against", "branch"]) {
        Ok(_) => bail!("expected non-main --against to be rejected"),
        Err(error) => error,
    };
    velvet_ballistics_workspace_tests::ensure!(
        error.to_string().contains("only 'main' is supported")
    )?;
    Ok(())
}

#[test]
fn compare_rejects_missing_against_value() -> crate::quality_perf::error::Result<()> {
    let error = match parse(&["perf-compare", "--against"]) {
        Ok(_) => bail!("expected missing --against value to be rejected"),
        Err(error) => error,
    };
    velvet_ballistics_workspace_tests::ensure!(error.to_string().contains("a value is required"))?;
    Ok(())
}

#[test]
fn compare_rejects_flag_like_against_value() -> crate::quality_perf::error::Result<()> {
    let error = match parse(&["perf-compare", "--against", "--budget", "x"]) {
        Ok(_) => bail!("expected flag-like --against value to be rejected"),
        Err(error) => error,
    };
    velvet_ballistics_workspace_tests::ensure!(error.to_string().contains("a value is required"))?;
    Ok(())
}

#[test]
fn report_emit_yaml_uses_defaults() -> Result<()> {
    let common = run_action(parse(&["perf-report", "--emit", "yaml"]))?;
    assert_common(&common, ".", DEFAULT_BUDGET, DEFAULT_EVIDENCE);
    Ok(())
}

#[test]
fn report_requires_emit_flag() -> crate::quality_perf::error::Result<()> {
    let error = match parse(&["perf-report"]) {
        Ok(_) => bail!("expected missing --emit to be rejected"),
        Err(error) => error,
    };
    velvet_ballistics_workspace_tests::ensure!(error.to_string().contains("--emit"))?;
    Ok(())
}

#[test]
fn report_rejects_non_yaml_emit_value() -> crate::quality_perf::error::Result<()> {
    let error = match parse(&["perf-report", "--emit", "json"]) {
        Ok(_) => bail!("expected non-yaml --emit to be rejected"),
        Err(error) => error,
    };
    velvet_ballistics_workspace_tests::ensure!(
        error.to_string().contains("only 'yaml' is supported")
    )?;
    Ok(())
}

#[test]
fn baseline_save_uses_defaults() -> Result<()> {
    let common = run_action(parse(&["perf-baseline", "save"]))?;
    assert_common(&common, ".", DEFAULT_BUDGET, DEFAULT_EVIDENCE);
    Ok(())
}

#[test]
fn baseline_requires_save_action() -> crate::quality_perf::error::Result<()> {
    let error = match parse(&["perf-baseline"]) {
        Ok(_) => bail!("expected missing save action to be rejected"),
        Err(error) => error,
    };
    velvet_ballistics_workspace_tests::ensure!(error.to_string().contains("expected 'save'"))?;
    Ok(())
}

#[test]
fn baseline_rejects_unknown_action() -> crate::quality_perf::error::Result<()> {
    let error = match parse(&["perf-baseline", "load"]) {
        Ok(_) => bail!("expected unknown baseline action to be rejected"),
        Err(error) => error,
    };
    velvet_ballistics_workspace_tests::ensure!(error.to_string().contains("expected 'save'"))?;
    Ok(())
}

#[test]
fn missing_subcommand_is_rejected() -> crate::quality_perf::error::Result<()> {
    let error = match parse(&[]) {
        Ok(_) => bail!("expected missing subcommand to be rejected"),
        Err(error) => error,
    };
    velvet_ballistics_workspace_tests::ensure!(
        error.to_string().contains("a subcommand is required")
    )?;
    Ok(())
}

#[test]
fn unknown_subcommand_is_rejected() -> crate::quality_perf::error::Result<()> {
    let error = match parse(&["perf-frobnicate"]) {
        Ok(_) => bail!("expected unknown subcommand to be rejected"),
        Err(error) => error,
    };
    velvet_ballistics_workspace_tests::ensure!(
        error.to_string().contains("unexpected subcommand")
    )?;
    Ok(())
}

#[test]
fn custom_budget_and_evidence_are_captured() -> Result<()> {
    let common = run_action(parse(&[
        "perf-compare",
        "--against",
        "main",
        "--budget",
        "b.yaml",
        "--evidence",
        "e.jsonl",
    ]))?;
    assert_common(&common, ".", "b.yaml", "e.jsonl");
    Ok(())
}

#[test]
fn inline_flag_value_is_supported() -> Result<()> {
    let common = run_action(parse(&[
        "perf-compare",
        "--against=main",
        "--budget=b.yaml",
    ]))?;
    assert_common(&common, ".", "b.yaml", DEFAULT_EVIDENCE);
    Ok(())
}

#[test]
fn duplicate_flags_are_last_wins() -> Result<()> {
    let common = run_action(parse(&[
        "perf-compare",
        "--against",
        "main",
        "--budget",
        "first.yaml",
        "--budget",
        "second.yaml",
    ]))?;
    assert_common(&common, ".", "second.yaml", DEFAULT_EVIDENCE);
    Ok(())
}

#[test]
fn operand_separator_disables_flag_parsing() -> Result<()> {
    let common = run_action(parse(&[
        "perf-compare",
        "--against",
        "main",
        "--",
        "not-a-flag",
    ]))?;
    assert_common(&common, "not-a-flag", DEFAULT_BUDGET, DEFAULT_EVIDENCE);
    Ok(())
}

#[test]
fn second_positional_operand_is_rejected() -> crate::quality_perf::error::Result<()> {
    let error = match parse(&["perf-compare", "--against", "main", "one", "two"]) {
        Ok(_) => bail!("expected second operand to be rejected"),
        Err(error) => error,
    };
    velvet_ballistics_workspace_tests::ensure!(error.to_string().contains("unexpected argument"))?;
    Ok(())
}

#[test]
fn third_positional_operand_is_also_rejected() -> crate::quality_perf::error::Result<()> {
    let error = match parse(&["perf-compare", "--against", "main", "one", "two", "three"]) {
        Ok(_) => bail!("expected third operand to be rejected"),
        Err(error) => error,
    };
    velvet_ballistics_workspace_tests::ensure!(error.to_string().contains("unexpected argument"))?;
    Ok(())
}
