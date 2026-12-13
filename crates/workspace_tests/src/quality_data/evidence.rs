//! `ai-evidence`: checks `.evidence/<bead>/evidence.yaml` against MASTER §77.3.
//! Every problem is collected and reported together; any problem fails the gate.
//! `git_commit` must be the active HEAD. Log and changed-file paths must be
//! relative, resolve to files inside the root, and tests must map to runnable
//! registry records.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use serde::Deserialize;
use serde_yaml::Value;

use super::beads::read_file;
use super::nextest::Listing;
use super::registry::{self, TestEntry};
use super::{Failure, count, key, ok_map};

const KIND: &str = "AiImplementationEvidence";
/// Optional §77.3 fields accepted without being checked here.
const OPTIONAL_FIELDS: &[&str] = &[
    "phase",
    "model_notes",
    "public_api_changed",
    "hot_path_changed",
    "benchmarks",
    "remaining_risk",
];

#[derive(Debug, Deserialize)]
struct Evidence {
    kind: String,
    bead: String,
    git_commit: String,
    files_changed: Vec<String>,
    commands: Vec<CommandRecord>,
    tests_added: Vec<String>,
    #[serde(flatten)]
    other: BTreeMap<String, Value>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CommandRecord {
    command: String,
    exit_code: i64,
    log: String,
}

pub(crate) fn run(root: &str, bead: &str) -> Result<Value, Failure> {
    let text = read_file(
        &Path::new(root)
            .join(".evidence")
            .join(bead)
            .join("evidence.yaml"),
    )?;
    let evidence: Evidence = serde_yaml::from_str(&text)
        .map_err(|e| Failure::gate(format!("evidence for {bead} does not match schema: {e}")))?;
    let tests = registry::load_tests(root)?;
    let listing = Listing::load(root)?;

    let mut problems = Vec::new();
    if evidence.kind != KIND {
        problems.push(format!("kind must be {KIND}, found {}", evidence.kind));
    }
    if evidence.bead != bead {
        problems.push(format!(
            "evidence bead {} does not match {bead}",
            evidence.bead
        ));
    }
    for field in evidence.other.keys() {
        if !OPTIONAL_FIELDS.contains(&field.as_str()) {
            problems.push(format!("unknown evidence field: {field}"));
        }
    }
    let head = check_commit(root, &evidence.git_commit, &mut problems)?;
    check_commands(root, &evidence.commands, &mut problems);
    check_files(root, &evidence.files_changed, &mut problems);
    check_tests(&evidence.tests_added, &tests, &listing, &mut problems);
    if !problems.is_empty() {
        return Err(Failure::gate(format!(
            "evidence for {bead}: {}",
            problems.join("; ")
        )));
    }
    Ok(ok_map(vec![
        ("bead", key(bead)),
        ("git_commit", key(&head)),
        ("commands", count(evidence.commands.len())),
        ("files_changed", count(evidence.files_changed.len())),
        ("tests_added", count(evidence.tests_added.len())),
    ]))
}

/// Requires `sha` to be a 7-40 digit hex prefix of the active HEAD. Returns
/// the full HEAD sha.
fn check_commit(root: &str, sha: &str, problems: &mut Vec<String>) -> Result<String, Failure> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--verify", "HEAD"])
        .output()
        .map_err(|e| Failure::gate(format!("cannot run git: {e}")))?;
    if !output.status.success() {
        return Err(Failure::gate("cannot resolve HEAD"));
    }
    let head = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let hex_ok = (7..=40).contains(&sha.len()) && sha.chars().all(|c| c.is_ascii_hexdigit());
    if !hex_ok {
        problems.push(format!("git_commit is not a 7-40 digit hex sha: {sha:?}"));
    } else if !head.starts_with(&sha.to_ascii_lowercase()) {
        problems.push(format!("git_commit {sha} is not the active HEAD {head}"));
    }
    Ok(head)
}

fn check_commands(root: &str, commands: &[CommandRecord], problems: &mut Vec<String>) {
    if commands.is_empty() {
        problems.push("commands is empty".to_owned());
    }
    for record in commands {
        if record.command.trim().is_empty() {
            problems.push("a command entry has an empty command".to_owned());
        }
        if record.exit_code != 0 {
            problems.push(format!(
                "command {:?} exited {}",
                record.command, record.exit_code
            ));
        }
        match contained_file(root, &record.log) {
            Ok(path) => {
                let nonempty = std::fs::metadata(&path).is_ok_and(|m| m.len() > 0);
                if !nonempty {
                    problems.push(format!("log is empty: {}", record.log));
                }
            }
            Err(problem) => problems.push(format!("log {problem}")),
        }
    }
}

fn check_files(root: &str, paths: &[String], problems: &mut Vec<String>) {
    if paths.is_empty() {
        problems.push("files_changed is empty".to_owned());
    }
    for path in paths {
        if let Err(problem) = contained_file(root, path) {
            problems.push(format!("files_changed {problem}"));
        }
    }
}

/// Each `tests_added` entry is a leaf name or `module::name`. It must match
/// exactly one registry record that nextest lists as runnable.
fn check_tests(
    tests_added: &[String],
    tests: &[TestEntry],
    listing: &Listing,
    problems: &mut Vec<String>,
) {
    if tests_added.is_empty() {
        problems.push("tests_added is empty".to_owned());
    }
    for name in tests_added {
        let qualified = name.contains("::");
        let matches: Vec<&TestEntry> = tests
            .iter()
            .filter(|t| {
                if qualified {
                    t.full_name() == name.as_str()
                } else {
                    t.name == name.as_str()
                }
            })
            .collect();
        match matches.as_slice() {
            [] => problems.push(format!(
                "tests_added {name} is not a registered required test"
            )),
            [test] => {
                let presence = listing.presence(&test.krate, &test.full_name());
                if !presence.is_runnable() {
                    problems.push(format!(
                        "tests_added {name} is {} in {}",
                        presence.label(),
                        test.krate
                    ));
                }
            }
            many => problems.push(format!(
                "tests_added {name} matches {} registered tests; use module::name",
                many.len()
            )),
        }
    }
}

/// Resolves `rel` under `root` after rejecting absolute paths, `..`, and
/// symlinks that leave the root. Returns the canonical file path.
fn contained_file(root: &str, rel: &str) -> Result<PathBuf, String> {
    let relative = Path::new(rel);
    let normal = !rel.is_empty()
        && relative
            .components()
            .all(|c| matches!(c, Component::Normal(_)));
    if !normal {
        return Err(format!("is not a safe relative path: {rel:?}"));
    }
    let base = Path::new(root)
        .canonicalize()
        .map_err(|e| format!("root cannot be canonicalized: {e}"))?;
    let full = base
        .join(relative)
        .canonicalize()
        .map_err(|_| format!("does not exist: {rel}"))?;
    if !full.starts_with(&base) {
        return Err(format!("escapes the repository root: {rel}"));
    }
    if !full.is_file() {
        return Err(format!("is not a file: {rel}"));
    }
    Ok(full)
}
