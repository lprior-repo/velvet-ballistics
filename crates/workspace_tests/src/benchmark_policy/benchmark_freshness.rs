use std::path::Path;
use std::process::{Command, Output};

use crate::benchmark_policy::error::{Context, bail};

const PERF_RELEVANT_PATHS: &[&str] = &[
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "rust-toolchain",
    ".cargo/",
    "crates/",
    "xtask/",
    "contracts/perf-budget.yaml",
    "fixtures/",
    "scripts/",
    ".moon/",
];

const UNTRACKED_EXCLUDES: &[&str] = &["target", ".git", ".jj", ".moon/cache"];

pub(crate) fn validate_evidence_freshness(
    root: &Path,
    evidence_commit: &str,
    current_commit: &str,
    line_number: usize,
) -> crate::benchmark_policy::error::Result<()> {
    let resolved = resolve_commit(root, evidence_commit, line_number)?;

    if !is_ancestor(root, &resolved, current_commit)? {
        bail!(
            "benchmark evidence line {line_number} commit {evidence_commit} is not an ancestor of current HEAD {current_commit}"
        );
    }

    validate_changed_inputs(root, &resolved, evidence_commit, line_number)?;

    let untracked = find_untracked_relevant_files(root)?;
    if !untracked.is_empty() {
        bail!(
            "benchmark evidence line {line_number} is stale: untracked performance-relevant files exist: {}",
            untracked.join(", ")
        );
    }

    Ok(())
}

pub(crate) fn resolve_commit(
    root: &Path,
    commit: &str,
    line_number: usize,
) -> crate::benchmark_policy::error::Result<String> {
    let spec = format!("{commit}^{{commit}}");
    let output = run_git(root, &["rev-parse", "--verify", &spec])?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!(
            "benchmark evidence line {line_number} commit {commit} is not a valid commit: {}",
            stderr.trim()
        );
    }

    let sha = String::from_utf8(output.stdout)
        .with_context(|| format!("decode git rev-parse output for commit {commit}"))?;
    let sha = sha.trim();
    if sha.len() != 40 || !sha.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        bail!(
            "benchmark evidence line {line_number} git rev-parse returned unexpected value for commit {commit}: {sha}"
        );
    }
    Ok(sha.to_owned())
}

fn is_ancestor(
    root: &Path,
    ancestor: &str,
    descendant: &str,
) -> crate::benchmark_policy::error::Result<bool> {
    let output = run_git(root, &["merge-base", "--is-ancestor", ancestor, descendant])?;
    match output.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            bail!(
                "git merge-base --is-ancestor {ancestor} {descendant} failed: {}",
                stderr.trim()
            );
        }
    }
}

fn changed_paths_vs_working_tree(
    root: &Path,
    measured_commit: &str,
) -> crate::benchmark_policy::error::Result<Vec<String>> {
    let output = run_git(
        root,
        &["diff", "--no-renames", "-z", "--name-only", measured_commit],
    )?;
    match output.status.code() {
        Some(0) | Some(1) => {}
        _ => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            bail!(
                "git diff against working tree for {measured_commit} failed: {}",
                stderr.trim()
            );
        }
    }

    decode_diff_paths(output, measured_commit)
}

fn decode_diff_paths(
    output: Output,
    measured_commit: &str,
) -> crate::benchmark_policy::error::Result<Vec<String>> {
    let stdout = String::from_utf8(output.stdout).with_context(|| {
        format!("decode git diff paths for {measured_commit} vs working tree (path not UTF-8)")
    })?;
    Ok(stdout
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect())
}

fn is_perf_relevant_path(path: &str) -> bool {
    PERF_RELEVANT_PATHS.iter().any(|pattern| {
        let pattern = *pattern;
        if pattern.ends_with('/') {
            path.starts_with(pattern)
        } else {
            path == pattern
        }
    })
}

fn find_untracked_relevant_files(
    root: &Path,
) -> crate::benchmark_policy::error::Result<Vec<String>> {
    let mut args: Vec<&str> = vec!["ls-files", "--others", "-z"];
    for exclude in UNTRACKED_EXCLUDES {
        args.push("--exclude");
        args.push(exclude);
    }
    args.push("--");
    for pattern in PERF_RELEVANT_PATHS {
        args.push(pattern.trim_end_matches('/'));
    }

    let output = run_git(root, &args)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("git ls-files untracked files failed: {}", stderr.trim());
    }

    let stdout = String::from_utf8(output.stdout)
        .with_context(|| "decode git ls-files untracked paths (path not UTF-8)".to_string())?;
    Ok(stdout
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect())
}

pub(crate) fn current_head_commit(root: &Path) -> crate::benchmark_policy::error::Result<String> {
    let output = run_git(root, &["rev-parse", "HEAD"])?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("git rev-parse HEAD failed: {}", stderr.trim());
    }
    let stdout = String::from_utf8(output.stdout).context("decode git rev-parse HEAD output")?;
    let commit = stdout.trim();
    validate_commit_format(commit, "current HEAD")?;
    Ok(commit.to_owned())
}

pub(crate) fn validate_commit_format(
    commit: &str,
    label: &str,
) -> crate::benchmark_policy::error::Result<()> {
    let len = commit.len();
    if !(7..=40).contains(&len) || !commit.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        bail!("{label} must be 7-40 ASCII hex chars");
    }
    Ok(())
}

fn run_git(root: &Path, args: &[&str]) -> crate::benchmark_policy::error::Result<Output> {
    Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .with_context(|| format!("run git {}", args.join(" ")))
}

#[cfg(test)]
#[path = "benchmark_freshness_tests.rs"]
mod tests;

fn validate_changed_inputs(
    root: &Path,
    resolved: &str,
    evidence_commit: &str,
    line_number: usize,
) -> crate::benchmark_policy::error::Result<()> {
    let changed = changed_paths_vs_working_tree(root, resolved)?;
    let relevant_changed = changed
        .into_iter()
        .filter(|path| is_perf_relevant_path(path))
        .collect::<Vec<_>>();
    if !relevant_changed.is_empty() {
        bail!(
            "benchmark evidence line {line_number} is stale: performance-relevant files differ from measured commit {evidence_commit}: {}",
            relevant_changed.join(", ")
        );
    }

    Ok(())
}
