#![forbid(unsafe_code)]

use serde_json::{Value, json};
use std::io::{self, Write};
use std::process::{Command, ExitCode};

#[path = "../quality_cli/checks.rs"]
mod checks;
#[path = "../quality_cli/review.rs"]
mod review;

const PACKAGE: &str = "velvet-ballistics-workspace-tests";
type Report = Result<Value, String>;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let report = match dispatch(&args) {
        Ok(None) => return ExitCode::SUCCESS,
        Ok(Some(value)) => value,
        Err(error) => json!({"status":"fail", "error":error}),
    };
    if serde_yaml::to_writer(io::stdout().lock(), &report).is_err()
        || report.get("status").and_then(Value::as_str) != Some("pass")
    {
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn delegate(binary: &str, args: &[String]) -> Result<Option<Value>, String> {
    let child = Command::new("cargo")
        .args([
            "run", "--quiet", "--locked", "-p", PACKAGE, "--bin", binary, "--",
        ])
        .args(args)
        .output()
        .map_err(|err| format!("cannot run {binary}: {err}"))?;
    if !child.stderr.is_empty() {
        io::stderr()
            .lock()
            .write_all(&child.stderr)
            .map_err(|e| e.to_string())?;
    }
    if child.stdout.is_empty() {
        return Err(format!("{binary} returned no report ({})", child.status));
    }
    io::stdout()
        .lock()
        .write_all(&child.stdout)
        .map_err(|e| e.to_string())?;
    if !child.status.success() {
        std::process::exit(child.status.code().unwrap_or(1));
    }
    Ok(None)
}

fn dispatch(args: &[String]) -> Result<Option<Value>, String> {
    let (name, rest) = args.split_first().ok_or("missing quality command")?;
    let binary = match name.as_str() {
        "ai-context" | "ai-plan" | "ai-evidence" | "test-plan" => "quality-data",
        "crash-lab" | "replay-lab" | "diff-test" => "quality-labs",
        "invariants" | "hotpath-scan" | "forbidden-scan" => "quality-invariants",
        "perf-compare" | "perf-baseline" | "perf-report" => "quality-perf",
        "repro" | "prop-test" | "fuzz-target" => "quality-repro",
        "alloc-check" => "quality-alloc",
        _ => return local(name, rest).map(Some),
    };
    delegate(binary, args)
}

fn local(name: &str, args: &[String]) -> Report {
    match (name, args) {
        ("ai-check", [flag, scope]) if flag == "--scope" => checks::fast(scope),
        ("cert-check", []) => checks::certificates(),
        ("api-diff", []) => checks::api(),
        ("loom", [flag, model]) if flag == "--model" => checks::loom(model),
        ("kani", [flag, harness]) if flag == "--harness" => checks::kani(harness),
        ("mutants", [flag, scope]) if flag == "--scope" && scope == "touched" => review::mutants(),
        ("review", [changed, emit, format])
            if changed == "--changed" && emit == "--emit" && format == "yaml" =>
        {
            review::patch()
        }
        ("why-failed", [path]) => review::explain(path),
        _ => Err(format!(
            "unknown quality command or invalid arguments: {name}"
        )),
    }
}
