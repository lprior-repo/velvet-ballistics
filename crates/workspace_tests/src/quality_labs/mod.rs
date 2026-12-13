mod args;
mod plan;

use std::fmt;
use std::io::{self, Write};
use std::path::Path;

const USAGE: &str = "usage: quality-labs diff-test --suite <ir-generated|replay|api-ipc|yaml-events|strict-simulated> | replay-lab | crash-lab --workflow <minimal|issue_triage> (--crash-at <action_dispatch|ActionScheduled|ActionCompletedBeforeSlotWrite> | --all-crash-points)";

#[derive(Debug)]
pub(crate) enum Failure {
    Usage(String),
    Unsupported(String),
    Io(io::Error),
    Serialize(serde_json::Error),
}

impl Failure {
    fn exit_code(&self) -> u8 {
        match self {
            Self::Usage(_) => 64,
            Self::Unsupported(_) => 65,
            Self::Io(_) | Self::Serialize(_) => 1,
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::Usage(_) => "usage",
            Self::Unsupported(_) => "unsupported",
            Self::Io(_) => "io",
            Self::Serialize(_) => "serialize",
        }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(detail) | Self::Unsupported(detail) => f.write_str(detail),
            Self::Io(error) => write!(f, "{error}"),
            Self::Serialize(error) => write!(f, "{error}"),
        }
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for Failure {
    fn from(error: serde_json::Error) -> Self {
        Self::Serialize(error)
    }
}

/// Runs one quality lab and writes a JSON document to `out`.
/// Returns the process exit code: 0 pass, 1 test failure or error,
/// 64 usage, 65 unsupported selection.
pub(crate) fn run(root: &Path, argv: &[String], out: &mut impl Write) -> u8 {
    let (code, document) = match execute(root, argv) {
        Ok(report) => (
            if report.nextest_exit == Some(0) { 0 } else { 1 },
            report.to_json(),
        ),
        Err(failure) => (
            failure.exit_code(),
            serde_json::json!({
                "status": "error",
                "error": { "kind": failure.kind(), "detail": failure.to_string() },
                "usage": USAGE,
            }),
        ),
    };
    let rendered = serde_json::to_string_pretty(&document).unwrap_or_else(|_| {
        String::from("{\"status\":\"error\",\"error\":{\"kind\":\"serialize\"}}")
    });
    match writeln!(out, "{rendered}") {
        Ok(()) => code,
        Err(_) => 1,
    }
}

struct Report {
    label: String,
    filter: String,
    packages: Vec<&'static str>,
    nextest_exit: Option<i32>,
}

impl Report {
    fn to_json(&self) -> serde_json::Value {
        let status = match self.nextest_exit {
            Some(0) => "pass",
            Some(_) => "fail",
            None => "error",
        };
        serde_json::json!({
            "status": status,
            "command": self.label,
            "packages": self.packages,
            "filter": self.filter,
            "nextest_exit": self.nextest_exit,
        })
    }
}

fn execute(root: &Path, argv: &[String]) -> Result<Report, Failure> {
    let command = args::parse(argv)?;
    let plan = plan::build(&command)?;
    let outcome = plan::execute(root, &plan)?;
    Ok(Report {
        label: plan.label,
        filter: outcome.filter,
        packages: outcome.packages,
        nextest_exit: outcome.exit,
    })
}
