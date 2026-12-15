use super::{Report, checks};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

fn git(args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    String::from_utf8(out.stdout).map_err(|e| e.to_string())
}

fn changed() -> Result<BTreeSet<String>, String> {
    let base = git(&["merge-base", "origin/main", "HEAD"])?;
    let tracked = git(&[
        "diff",
        "--no-renames",
        "--name-only",
        "-z",
        base.trim(),
        "--",
    ])?;
    let new = git(&["ls-files", "--others", "--exclude-standard", "-z"])?;
    Ok(tracked
        .split_terminator('\0')
        .chain(new.split_terminator('\0'))
        .map(str::to_owned)
        .collect())
}

fn classify(files: &BTreeSet<String>) -> Value {
    let mut areas = BTreeSet::new();
    let mut checks = BTreeSet::from(["ai-fast"]);
    let mut questions = BTreeSet::new();
    for file in files {
        if file.starts_with("crates/") && file.contains("/src/") && file.ends_with(".rs") {
            areas.insert("public_api");
            checks.insert("api-diff");
        }
        if ["vb_runtime", "vb_core", "vb_expr", "vb_ipc"]
            .iter()
            .any(|c| file.starts_with(&format!("crates/{c}/src/")))
        {
            areas.insert("hot_path");
            checks.extend(["alloc-check:hotpath", "perf-compare:main"]);
            questions.insert("Does this add allocation after run admission?");
        }
        if file.starts_with("crates/vb_runtime/src/") {
            areas.insert("concurrency");
            checks.insert("verify-loom");
        }
        if file.starts_with("crates/vb_storage/src/")
            || file.starts_with("crates/vb_runtime/src/")
            || file.contains("/journal/")
        {
            areas.insert("durability");
            checks.extend(["crash-lab:all", "replay-lab", "perf-compare:main"]);
            questions.insert(
                "Does this preserve journal-before-dispatch and completion-before-mutation?",
            );
        }
        if file.starts_with("crates/vb_ipc/src/") {
            areas.insert("ipc");
            checks.extend(["kani:ipc_header_bounds", "diff-test:api-ipc", "fuzz-smoke"]);
        }
        if file.ends_with("Cargo.toml") || file.ends_with("Cargo.lock") {
            areas.insert("dependencies");
            checks.insert("supply-chain");
        }
    }
    json!({"kind":"PatchReviewReport", "status":"pass", "risk":if areas.is_empty() {"low"} else {"high"},
        "areas":areas, "files_changed":files, "required_checks":checks, "blocking_questions":questions})
}

pub(super) fn patch() -> Report {
    let files = changed()?;
    if files.is_empty() {
        return Err("no changes relative to origin/main".into());
    }
    Ok(classify(&files))
}

pub(super) fn mutants() -> Report {
    let mut command = Command::new("cargo");
    command.args([
        "mutants",
        "--workspace",
        "--timeout",
        "60",
        "--output",
        "target/quality-mutants",
    ]);
    let mut selected = false;
    for file in changed()? {
        if !file.starts_with("crates/")
            || !file.contains("/src/")
            || !file.ends_with(".rs")
            || !Path::new(&file).is_file()
        {
            continue;
        }
        if file.contains(['*', '?', '[', ']', '{', '}', '\\']) {
            return Err(format!("cannot select a literal mutation path: {file}"));
        }
        command.args(["--file", &file]);
        selected = true;
    }
    if !selected {
        return Err("no touched Rust sources to mutate".into());
    }
    checks::run("mutants", &mut command)
}

pub(super) fn explain(path: &str) -> Report {
    let file = std::fs::File::open(path).map_err(|err| format!("{path}: {err}"))?;
    let report: Value = serde_yaml::from_reader(file).map_err(|err| format!("{path}: {err}"))?;
    let failed = |v: &Value| {
        matches!(
            v.get("status").and_then(Value::as_str),
            Some("fail" | "error" | "failed")
        )
    };
    let cause = report
        .get("commands")
        .and_then(Value::as_array)
        .and_then(|rows| rows.iter().find(|row| failed(row)))
        .or_else(|| failed(&report).then_some(&report))
        .ok_or("report has no failure")?;
    let name = cause
        .get("name")
        .or_else(|| cause.get("command"))
        .and_then(Value::as_str)
        .unwrap_or("quality check");
    let (why, fix) = match name {
        "hotpath-scan" => (
            "Hot transitions must avoid allocation and formatting.",
            "Move formatting to the cold path and reserve storage at admission.",
        ),
        "forbidden-scan" => (
            "The patch crosses a source safety boundary.",
            "Replace the flagged operation with a checked operation or move boundary code out of the runtime.",
        ),
        "fmt" => (
            "The patch is not in canonical Rust format.",
            "Format the reported files with the pinned rustfmt.",
        ),
        "clippy" => (
            "A denied source lint failed.",
            "Fix the first diagnostic without suppressing the lint.",
        ),
        "nextest" => (
            "The behavioral contract did not pass.",
            "Replay the failing test with the recorded seed and compare its result to the contract.",
        ),
        _ => (
            "The required check did not succeed.",
            "Resolve the first reported error and rerun the failing command.",
        ),
    };
    Ok(
        json!({"kind":"FailureExplanation", "status":"pass", "summary":format!("{name} failed"), "why_it_matters":why, "fix":[fix], "failure":cause}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_patch_preserves_both_wire_and_durability_obligations() -> Result<(), String> {
        let report = classify(&BTreeSet::from([
            "crates/vb_ipc/src/frame.rs".into(),
            "crates/vb_storage/src/journal.rs".into(),
        ]));
        let checks = report
            .get("required_checks")
            .and_then(Value::as_array)
            .ok_or("checks absent")?;
        for obligation in [
            "kani:ipc_header_bounds",
            "crash-lab:all",
            "replay-lab",
            "alloc-check:hotpath",
        ] {
            velvet_ballistics_workspace_tests::ensure!(
                checks.iter().any(|v| v == obligation),
                "lost {obligation}"
            )?;
        }
        Ok(())
    }
}
