//! `quality-perf`: performance-budget gating and `main`-baseline comparison.
//!
//! The binary never re-implements budget or evidence validation. Every validity
//! check is delegated to the sibling `benchmark-policy` regression gate; this
//! module only orchestrates the three subcommands, resolves git state, and
//! renders structured YAML. It fails closed: any gate rejection, cross-check
//! mismatch, or I/O failure is a non-zero exit with a machine-readable report.
//!
//! Subcommands:
//!
//! * `perf-compare --against main` — crosscheck evidence against the saved
//!   `main` baseline (metric identity, machine/environment, result values).
//! * `perf-report --emit yaml` — render the current validated evidence as YAML.
//! * `perf-baseline save` — persist the validated measurements at HEAD as the
//!   `main` baseline, refusing to overwrite an existing baseline.

mod baseline;
mod cli;
mod compare;
mod error;
mod evidence;
mod gate;
mod git;
mod output;
mod report;

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use crate::quality_perf::cli::Action;
use crate::quality_perf::error::QualityPerfError;

const HELP: &str = "\
quality-perf: performance-budget gating and main-baseline comparison.

USAGE:
    quality-perf <SUBCOMMAND> [OPTIONS] [ROOT]

SUBCOMMANDS:
    perf-compare   Crosscheck current evidence against the saved main baseline.
                   Requires --against main.
    perf-report    Render the current validated evidence as YAML.
                   Requires --emit yaml.
    perf-baseline  Manage the main benchmark baseline.
                   Requires the 'save' action.

OPTIONS:
    -h, --help             Print help.
        --budget <FILE>    Performance budget (default: contracts/perf-budget.yaml).
        --evidence <FILE>  Benchmark evidence (default: evidence/benchmark-evidence.jsonl).

EXIT STATUS:
    0  success
    1  policy or cross-check failure (structured YAML report on stdout)
    2  usage error (plain text on stderr)
";

/// Entry point: parse argv, dispatch, and map the outcome to an exit status.
pub(crate) fn run_cli() -> ExitCode {
    match cli::parse_cli(std::env::args_os().skip(1)) {
        Ok(cli::CliAction::Help) => {
            write_help();
            ExitCode::SUCCESS
        }
        Ok(cli::CliAction::Run(action)) => execute(action),
        Err(error) => report_error(error),
    }
}

fn execute(action: Action) -> ExitCode {
    let result = match action {
        Action::Compare(common) => compare::run(&PathBuf::from(&common.root), &common.budget, &common.evidence),
        Action::Report(common) => report::run(&PathBuf::from(&common.root), &common.budget, &common.evidence),
        Action::BaselineSave(common) => baseline::run(&PathBuf::from(&common.root), &common.budget, &common.evidence),
    };
    match result {
        Ok(value) => emit_success(&value),
        Err(error) => report_error(error),
    }
}

fn emit_success(value: &serde_yaml::Value) -> ExitCode {
    match serde_yaml::to_string(value) {
        Ok(text) => match write_all_stdout(&text) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        },
        Err(error) => write_stderr_line(
            &format!("error: serialize report: {error}\n"),
            ExitCode::FAILURE,
        ),
    }
}

fn report_error(error: QualityPerfError) -> ExitCode {
    match error {
        QualityPerfError::Usage(message) => write_stderr_line(&message, ExitCode::from(2)),
        QualityPerfError::Message(message) => write_stderr_line(
            &format!("error: {message}\n"),
            ExitCode::FAILURE,
        ),
        QualityPerfError::Structured(value) => match serde_yaml::to_string(&value) {
            Ok(text) => {
                write_all_stdout(&text).ok();
                ExitCode::FAILURE
            }
            Err(error) => write_stderr_line(
                &format!("error: serialize failure report: {error}\n"),
                ExitCode::FAILURE,
            ),
        },
    }
}

fn write_help() {
    write_all_stdout(HELP).ok();
}

fn write_all_stdout(text: &str) -> std::io::Result<()> {
    std::io::stdout().write_all(text.as_bytes())
}

fn write_stderr_line(message: &str, status: ExitCode) -> ExitCode {
    match std::io::stderr().write_all(message.as_bytes()) {
        Ok(()) => status,
        Err(_) => ExitCode::FAILURE,
    }
}

#[cfg(test)]
#[path = "cli_tests.rs"]
mod cli_tests;
#[cfg(test)]
#[path = "compare_tests.rs"]
mod compare_tests;
#[cfg(test)]
#[path = "baseline_tests.rs"]
mod baseline_tests;
#[cfg(test)]
#[path = "evidence_tests.rs"]
mod evidence_tests;
#[cfg(test)]
#[path = "git_tests.rs"]
mod git_tests;