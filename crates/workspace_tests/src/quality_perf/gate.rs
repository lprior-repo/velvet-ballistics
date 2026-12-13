//! Delegation of every validity check to the `benchmark-policy` regression gate.
//!
//! `quality-perf` never re-implements budget or evidence validation. It runs the
//! `benchmark-policy` binary that sits next to the current executable and treats
//! anything other than a clean `BenchmarkRegressionPolicyOk ...` protocol line as
//! a hard failure. The gate binary is a sibling of `current_exe()`; if it is
//! absent the tool fails closed rather than silently skipping validation.

use std::path::{Path, PathBuf};
use std::process::Command;

const OK_PREFIX: &str = "BenchmarkRegressionPolicyOk";

/// The subset of the gate protocol that `quality-perf` needs.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct GateOutcome {
    /// Number of evidence claims the gate validated.
    pub(crate) claims: usize,
}

/// Run the `benchmark-policy` gate against `budget`/`evidence` rooted at `root`.
///
/// On success returns the parsed protocol outcome. On any failure returns the
/// reason text the caller renders into a structured report.
pub(crate) fn run_gate(
    root: &Path,
    budget: &str,
    evidence: &str,
) -> std::result::Result<GateOutcome, String> {
    let gate = locate_gate()?;
    let output = Command::new(&gate)
        .arg("--budget")
        .arg(budget)
        .arg("--evidence")
        .arg(evidence)
        .arg(root)
        .output()
        .map_err(|e| {
            format!(
                "failed to run benchmark-policy gate {}: {e}",
                gate.display()
            )
        })?;
    if !output.status.success() {
        return Err(gate_failure_reason(&output));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_protocol(&stdout)
}

fn gate_failure_reason(output: &std::process::Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let reason = stderr.trim();
    if reason.is_empty() {
        format!(
            "benchmark-policy gate rejected the evidence (exit status {})",
            output.status
        )
    } else {
        reason.to_string()
    }
}

fn locate_gate() -> std::result::Result<PathBuf, String> {
    let exe =
        std::env::current_exe().map_err(|e| format!("resolve current executable: {e}"))?;
    let dir = exe
        .parent()
        .ok_or_else(|| String::from("current executable has no parent directory"))?;
    let gate = dir.join("benchmark-policy");
    if !gate.is_file() {
        return Err(format!(
            "benchmark-policy gate binary not found at {}",
            gate.display()
        ));
    }
    Ok(gate)
}

fn parse_protocol(stdout: &str) -> std::result::Result<GateOutcome, String> {
    let trimmed = stdout.trim();
    if !trimmed.starts_with(OK_PREFIX) {
        return Err(format!("unexpected benchmark-policy output: {trimmed}"));
    }
    let mut claims: Option<usize> = None;
    for token in trimmed.split_whitespace().skip(1) {
        if let Some(value) = token.strip_prefix("claims=") {
            claims = Some(
                value
                    .parse::<usize>()
                    .map_err(|_| format!("malformed claims count in gate output: {value}"))?,
            );
        }
    }
    let claims =
        claims.ok_or_else(|| String::from("missing claims= field in benchmark-policy output"))?;
    Ok(GateOutcome { claims })
}