use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::error::AllocCheckError;
use super::process::run;

#[derive(Debug)]
pub(crate) struct Profile {
    pub(crate) test_passed: bool,
    pub(crate) allocations: u64,
}

pub(crate) fn profile(exe: &Path, test: &str, marker: &str) -> Result<Profile, AllocCheckError> {
    let dir = tempfile::tempdir()?;
    let prefix = dir.path().join("heaptrack");
    let recorded = run(
        "heaptrack",
        Command::new("heaptrack")
            .arg("--record-only")
            .arg("-o")
            .arg(&prefix)
            .arg(exe)
            .arg(test)
            .args(["--exact", "--test-threads=1"]),
    )?;
    let stdout = String::from_utf8_lossy(&recorded.stdout);
    let test_passed = recorded.status.success() && stdout.contains("1 passed; 0 failed");

    let data = single_data_file(dir.path())?;
    let stacks_path = dir.path().join("stacks.txt");
    let printed = run(
        "heaptrack_print",
        Command::new("heaptrack_print")
            .arg("-f")
            .arg(&data)
            .arg("-F")
            .arg(&stacks_path)
            .args(["--flamegraph-cost-type", "allocations"]),
    )?;
    if !printed.status.success() {
        return Err(AllocCheckError::PrintFailed {
            stderr: String::from_utf8_lossy(&printed.stderr).into_owned(),
        });
    }
    let stacks = fs::read_to_string(&stacks_path)?;
    if stacks.trim().is_empty() {
        return Err(AllocCheckError::NoStacks {
            test: test.to_owned(),
        });
    }
    Ok(Profile {
        test_passed,
        allocations: count_marked_allocations(&stacks, marker)?,
    })
}

fn single_data_file(dir: &Path) -> Result<PathBuf, AllocCheckError> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_file() {
            found.push(path);
        }
    }
    match found.as_slice() {
        [only] => Ok(only.clone()),
        _ => Err(AllocCheckError::DataFileCount {
            dir: dir.to_path_buf(),
            count: found.len(),
        }),
    }
}

pub(crate) fn count_marked_allocations(stacks: &str, marker: &str) -> Result<u64, AllocCheckError> {
    let mut total = 0u64;
    for line in stacks.lines().filter(|line| line.contains(marker)) {
        let malformed = || AllocCheckError::MalformedStack {
            line: line.to_owned(),
        };
        let (_, count) = line.rsplit_once(' ').ok_or_else(malformed)?;
        let count: u64 = count.parse().map_err(|_| malformed())?;
        total = total.saturating_add(count);
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_only_stacks_containing_marker() {
        let stacks =
            "a;qa_marker_hot_expr;b 5\nc;qa_marker_hot_transition 7\nqa_marker_hot_expr 2\n";
        assert!(matches!(
            count_marked_allocations(stacks, "qa_marker_hot_expr"),
            Ok(7)
        ));
        assert!(matches!(
            count_marked_allocations(stacks, "qa_marker_missing"),
            Ok(0)
        ));
    }

    #[test]
    fn rejects_marked_line_with_unparsable_count() {
        let stacks = "a;qa_marker_hot_expr x\n";
        assert!(count_marked_allocations(stacks, "qa_marker_hot_expr").is_err());
    }
}
