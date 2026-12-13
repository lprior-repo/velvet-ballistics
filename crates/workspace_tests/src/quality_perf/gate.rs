use std::path::Path;
use std::process::Command;

const OK_PREFIX: &str = "BenchmarkRegressionPolicyOk";

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct GateOutcome {
    pub(crate) claims: usize,
}

pub(crate) fn run_gate(
    root: &Path,
    budget: &str,
    evidence: &str,
) -> std::result::Result<GateOutcome, String> {
    let output = Command::new("cargo")
        .args([
            "run",
            "--quiet",
            "--locked",
            "-p",
            env!("CARGO_PKG_NAME"),
            "--bin",
            "benchmark-policy",
            "--",
        ])
        .arg("--budget")
        .arg(budget)
        .arg("--evidence")
        .arg(evidence)
        .arg(root)
        .output()
        .map_err(|e| format!("failed to run benchmark-policy: {e}"))?;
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
