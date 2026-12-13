use std::path::Path;
use std::process::Command;

const MAIN_CANDIDATES: [&str; 2] = ["origin/main", "main"];

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct MainRef {
    pub(crate) name: String,
    pub(crate) commit: String,
}

pub(crate) fn head_commit(root: &Path) -> std::result::Result<String, String> {
    let commit = run_rev_parse(root, "HEAD")?;
    validate_commit_format(&commit, "HEAD")
}

pub(crate) fn resolve_main(root: &Path) -> std::result::Result<MainRef, String> {
    for candidate in MAIN_CANDIDATES {
        if let Ok(commit) = run_rev_parse(root, candidate) {
            return validate_commit_format(&commit, candidate).map(|commit| MainRef {
                name: String::from(candidate),
                commit,
            });
        }
    }
    Err(String::from(
        "could not resolve main (tried origin/main and main)",
    ))
}

fn run_rev_parse(root: &Path, candidate: &str) -> std::result::Result<String, String> {
    let target = format!("{candidate}^{{commit}}");
    let output = Command::new("git")
        .arg("rev-parse")
        .arg("--verify")
        .arg(&target)
        .current_dir(root)
        .output()
        .map_err(|e| format!("run git rev-parse --verify {target}: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "git rev-parse --verify {target} failed: {}",
            stderr.trim()
        ));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(stdout.trim().to_string())
}

pub(crate) fn validate_commit_format(
    commit: &str,
    label: &str,
) -> std::result::Result<String, String> {
    if commit.len() == 40 && commit.bytes().all(is_lower_hex) {
        Ok(String::from(commit))
    } else {
        Err(format!("invalid commit hash for {label}: {commit}"))
    }
}

fn is_lower_hex(byte: u8) -> bool {
    byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
}
