//! Strict argument parsing for the `quality-perf` CLI.
//!
//! Grammar (argv after the program name):
//!
//! ```text
//! quality-perf <SUBCOMMAND> [OPTIONS] [ROOT]
//! ```
//!
//! Subcommands:
//!
//! * `perf-compare  --against main [--budget B] [--evidence E] [ROOT]`
//! * `perf-report   --emit yaml    [--budget B] [--evidence E] [ROOT]`
//! * `perf-baseline save           [--budget B] [--evidence E] [ROOT]`
//!
//! The parser mirrors the `benchmark-policy` conventions: duplicate flags are
//! last-wins, `--flag=value` inline values are supported, `-h`/`--help` wins
//! anywhere in the flag region, `--` switches to operands-only, and a value that
//! looks like a flag is a missing-value error.

use std::ffi::OsString;

use crate::quality_perf::error::{QualityPerfError, Result};

pub(crate) const DEFAULT_BUDGET: &str = "contracts/perf-budget.yaml";
pub(crate) const DEFAULT_EVIDENCE: &str = "evidence/benchmark-evidence.jsonl";
const MAIN_VALUE: &str = "main";
const YAML_VALUE: &str = "yaml";
const SAVE_ACTION: &str = "save";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CliAction {
    Run(Action),
    Help,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Compare(Common),
    Report(Common),
    BaselineSave(Common),
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Common {
    pub(crate) root: String,
    pub(crate) budget: String,
    pub(crate) evidence: String,
}

#[derive(Default)]
struct Options {
    root: Option<String>,
    budget: Option<String>,
    evidence: Option<String>,
}

enum RegionResult {
    Continue,
    Help,
}

/// Parse the CLI arguments (already stripped of argv[0]).
pub(crate) fn parse_cli<A: Into<OsString>>(args: impl Iterator<Item = A>) -> Result<CliAction> {
    let mut args = args.map(|argument| {
        let argument: OsString = argument.into();
        argument
            .into_string()
            .map_err(|_| usage::argument_encoding())
    });
    let Some(first) = args.next() else {
        return Err(usage::missing_subcommand());
    };
    let first = first?;
    if is_help(&first) {
        return Ok(CliAction::Help);
    }
    match first.as_str() {
        "perf-compare" => parse_compare(args),
        "perf-report" => parse_report(args),
        "perf-baseline" => parse_baseline(args),
        other => Err(usage::unknown_subcommand(other)),
    }
}

fn parse_compare(mut args: impl Iterator<Item = Result<String>>) -> Result<CliAction> {
    let sub = "perf-compare";
    let mut options = Options::default();
    let mut against: Option<String> = None;
    match parse_flag_region(&mut args, &mut options, sub, Some("--against"), &mut against)? {
        RegionResult::Help => return Ok(CliAction::Help),
        RegionResult::Continue => {}
    }
    match against.as_deref() {
        Some(MAIN_VALUE) => Ok(CliAction::Run(Action::Compare(finalize(options)))),
        Some(other) => Err(usage::bad_value(sub, "--against", "<AGAINST>", other, MAIN_VALUE)),
        None => Err(usage::required_flag(sub, "--against", "<AGAINST>")),
    }
}

fn parse_report(mut args: impl Iterator<Item = Result<String>>) -> Result<CliAction> {
    let sub = "perf-report";
    let mut options = Options::default();
    let mut emit: Option<String> = None;
    match parse_flag_region(&mut args, &mut options, sub, Some("--emit"), &mut emit)? {
        RegionResult::Help => return Ok(CliAction::Help),
        RegionResult::Continue => {}
    }
    match emit.as_deref() {
        Some(YAML_VALUE) => Ok(CliAction::Run(Action::Report(finalize(options)))),
        Some(other) => Err(usage::bad_value(sub, "--emit", "<EMIT>", other, YAML_VALUE)),
        None => Err(usage::required_flag(sub, "--emit", "<EMIT>")),
    }
}

fn parse_baseline(mut args: impl Iterator<Item = Result<String>>) -> Result<CliAction> {
    let sub = "perf-baseline";
    let Some(first) = args.next() else {
        return Err(usage::missing_action(sub, SAVE_ACTION));
    };
    let first = first?;
    if is_help(&first) {
        return Ok(CliAction::Help);
    }
    if first != SAVE_ACTION {
        return Err(usage::missing_action(sub, SAVE_ACTION));
    }
    let mut options = Options::default();
    let mut unused: Option<String> = None;
    match parse_flag_region(&mut args, &mut options, sub, None, &mut unused)? {
        RegionResult::Help => return Ok(CliAction::Help),
        RegionResult::Continue => {}
    }
    Ok(CliAction::Run(Action::BaselineSave(finalize(options))))
}

fn parse_flag_region(
    args: &mut impl Iterator<Item = Result<String>>,
    options: &mut Options,
    sub: &str,
    specific_name: Option<&str>,
    specific_target: &mut Option<String>,
) -> Result<RegionResult> {
    let mut operands_only = false;
    while let Some(argument) = args.next() {
        let argument = argument?;
        if !operands_only && is_help(&argument) {
            return Ok(RegionResult::Help);
        }
        if !operands_only && argument == "--" {
            operands_only = true;
            continue;
        }
        if !operands_only && is_flag_like(&argument) {
            let (name, inline) = split_inline(&argument);
            if name == "--budget" {
                options.budget = Some(parse_value(name, inline, args)?);
            } else if name == "--evidence" {
                options.evidence = Some(parse_value(name, inline, args)?);
            } else if Some(name) == specific_name {
                *specific_target = Some(parse_value(name, inline, args)?);
            } else {
                return Err(usage::unknown(sub, &argument));
            }
        } else if options.root.is_none() {
            options.root = Some(argument);
        } else {
            return Err(usage::extra_argument(sub, &argument));
        }
    }
    Ok(RegionResult::Continue)
}

fn parse_value(
    name: &str,
    inline: Option<&str>,
    args: &mut impl Iterator<Item = Result<String>>,
) -> Result<String> {
    if let Some(value) = inline {
        return Ok(value.to_string());
    }
    let value = args
        .next()
        .transpose()?
        .ok_or_else(|| usage::missing(name))?;
    if is_flag_like(&value) {
        Err(usage::missing(name))
    } else {
        Ok(value)
    }
}

fn finalize(options: Options) -> Common {
    Common {
        root: options.root.unwrap_or_else(|| String::from(".")),
        budget: options.budget.unwrap_or_else(|| String::from(DEFAULT_BUDGET)),
        evidence: options.evidence.unwrap_or_else(|| String::from(DEFAULT_EVIDENCE)),
    }
}

fn split_inline(argument: &str) -> (&str, Option<&str>) {
    argument
        .split_once('=')
        .map_or((argument, None), |(name, value)| (name, Some(value)))
}

fn is_flag_like(token: &str) -> bool {
    token.starts_with('-') && token != "-"
}

fn is_help(flag: &str) -> bool {
    matches!(flag, "--help" | "-h")
}

mod usage {
    use crate::quality_perf::error::QualityPerfError;

    const TOP_USAGE: &str = "Usage: quality-perf <SUBCOMMAND> [OPTIONS] [ROOT]";
    const TRY_HELP: &str = "For more information, try '--help'.\n";

    pub(super) fn missing_subcommand() -> QualityPerfError {
        QualityPerfError::Usage(format!(
            "error: a subcommand is required\n\n{TOP_USAGE}\n\n{TRY_HELP}"
        ))
    }

    pub(super) fn unknown_subcommand(name: &str) -> QualityPerfError {
        QualityPerfError::Usage(format!(
            "error: unexpected subcommand '{name}' found\n\n{TOP_USAGE}\n\n{TRY_HELP}"
        ))
    }

    pub(super) fn missing_action(sub: &str, action: &str) -> QualityPerfError {
        QualityPerfError::Usage(format!(
            "error: expected '{action}'\n\n{}\n\n{TRY_HELP}",
            sub_usage(sub)
        ))
    }

    pub(super) fn required_flag(sub: &str, flag: &str, metavar: &str) -> QualityPerfError {
        QualityPerfError::Usage(format!(
            "error: the argument '{flag} {metavar}' is required\n\n{}\n\n{TRY_HELP}",
            sub_usage(sub)
        ))
    }

    pub(super) fn bad_value(
        sub: &str,
        flag: &str,
        metavar: &str,
        value: &str,
        allowed: &str,
    ) -> QualityPerfError {
        QualityPerfError::Usage(format!(
            "error: unexpected value '{value}' for '{flag} {metavar}'; only '{allowed}' is supported\n\n{}\n\n{TRY_HELP}",
            sub_usage(sub)
        ))
    }

    pub(super) fn unknown(sub: &str, argument: &str) -> QualityPerfError {
        let clean = argument.split_once('=').map_or(argument, |(name, _)| name);
        QualityPerfError::Usage(format!(
            "error: unexpected argument '{clean}' found\n\n{}\n\n{TRY_HELP}",
            sub_usage(sub)
        ))
    }

    pub(super) fn extra_argument(sub: &str, argument: &str) -> QualityPerfError {
        QualityPerfError::Usage(format!(
            "error: unexpected argument '{argument}' found\n\n{}\n\n{TRY_HELP}",
            sub_usage(sub)
        ))
    }

    pub(super) fn missing(flag: &str) -> QualityPerfError {
        let metavar = flag.trim_start_matches('-').to_ascii_uppercase();
        QualityPerfError::Usage(format!(
            "error: a value is required for '{flag} <{metavar}>' but none was supplied\n\n{TRY_HELP}"
        ))
    }

    pub(super) fn argument_encoding() -> QualityPerfError {
        QualityPerfError::Usage(format!(
            "error: arguments must be valid UTF-8\n\n{TOP_USAGE}\n\n{TRY_HELP}"
        ))
    }

    fn sub_usage(sub: &str) -> String {
        format!("Usage: quality-perf {sub} [OPTIONS] [ROOT]")
    }
}