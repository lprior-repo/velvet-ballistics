mod cli;
mod error;
mod probes;
mod process;
mod profile;
mod report;
mod run;

use std::io::{self, Write};
use std::process::ExitCode;

use report::{Report, Verdict};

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
    match writeln!(io::stderr().lock(), "quality-alloc: {message}") {
        Ok(()) => code,
        Err(_) => ExitCode::FAILURE,
    }
}
