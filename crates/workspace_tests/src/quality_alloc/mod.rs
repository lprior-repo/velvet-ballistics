//! Hot-path allocation gate: runs marker-instrumented probe tests under heaptrack
//! and attributes allocations by marker function name.

mod cli;
mod error;
mod heaptrack;
mod probes;
mod process;
mod report;
mod run;

use std::io::{self, Write};
use std::process::ExitCode;

use report::{Report, Verdict};

/// Runs the CLI against process arguments and returns the exit code.
pub(crate) fn main_exit() -> ExitCode {
    match cli::parse(std::env::args_os().skip(1)) {
        Ok(cli::Command::AllocCheck(cli::Suite::Hotpath)) => match run::hotpath() {
            Ok(report) => emit(&report),
            Err(error) => fail(&error.to_string(), ExitCode::FAILURE),
        },
        Err(usage) => fail(usage, ExitCode::from(2)),
    }
}

fn emit(report: &Report) -> ExitCode {
    let mut stdout = io::stdout().lock();
    let written = serde_json::to_writer_pretty(&mut stdout, report)
        .map_err(io::Error::from)
        .and_then(|()| stdout.write_all(b"\n"))
        .and_then(|()| stdout.flush());
    if let Err(error) = written {
        return fail(&format!("report write failed: {error}"), ExitCode::FAILURE);
    }
    match report.verdict {
        Verdict::Pass => ExitCode::SUCCESS,
        Verdict::Fail => ExitCode::FAILURE,
    }
}

fn fail(message: &str, code: ExitCode) -> ExitCode {
    let _ = writeln!(io::stderr().lock(), "quality-alloc: {message}");
    code
}
