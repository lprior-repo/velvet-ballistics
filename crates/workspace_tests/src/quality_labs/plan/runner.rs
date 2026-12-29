use super::{Failure, Path, Selector, unsupported};
use std::process::{Command, Stdio};

pub(super) fn run(root: &Path, selectors: &[&Selector]) -> Result<Option<i32>, Failure> {
    let expected = listed_count(selectors)?;
    let mut completed = std::collections::BTreeSet::new();
    for selector in selectors {
        for test in selector.tests {
            let output = command(root, selector, test).output()?;
            if !output.status.success() {
                return failed(test, &output);
            }
            let binary = selector.binary.unwrap_or(selector.package);
            let name = format!("{}::{binary}${test}", selector.package);
            if !confirmed(&output.stdout, &name) {
                return Err(unsupported(format!(
                    "expected exactly one completed test `{name}`"
                )));
            }
            completed.insert(name);
        }
    }
    if completed.len() != expected {
        return Err(unsupported(format!(
            "executed {} distinct tests, expected {expected}",
            completed.len()
        )));
    }
    Ok(Some(0))
}

fn listed_count(selectors: &[&Selector]) -> Result<usize, Failure> {
    if selectors.is_empty() || selectors.iter().any(|selector| selector.tests.is_empty()) {
        return Err(unsupported("empty quality-labs selector".to_owned()));
    }
    selectors
        .iter()
        .try_fold(0usize, |n, s| n.checked_add(s.tests.len()))
        .ok_or_else(|| Failure::Usage("selector count overflow".to_owned()))
}

fn failed(test: &str, output: &std::process::Output) -> Result<Option<i32>, Failure> {
    if output.status.code() == Some(4) {
        return Err(unsupported(format!(
            "quality-labs test `{test}` was not found"
        )));
    }
    std::io::Write::write_all(&mut std::io::stderr(), &output.stdout)?;
    Ok(output.status.code())
}

fn command(root: &Path, selector: &Selector, test: &str) -> Command {
    let mut process = Command::new("cargo");
    process
        .current_dir(root)
        .stderr(Stdio::inherit())
        .env("NEXTEST_EXPERIMENTAL_LIBTEST_JSON", "1")
        .args([
            "nextest",
            "run",
            "--no-fail-fast",
            "--no-tests=fail",
            "--message-format=libtest-json",
            "--message-format-version=0.1",
            "-p",
            selector.package,
        ]);
    if let Some(binary) = selector.binary {
        process.args(["--test", binary]);
    } else {
        process.arg("--lib");
    }
    process.arg("-E").arg(format!("test(={test})"));
    process
}

// Each exact selector runs separately. A zero exit alone does not attest to execution.
pub(super) fn confirmed(bytes: &[u8], name: &str) -> bool {
    let mut events = serde_json::Deserializer::from_slice(bytes).into_iter::<serde_json::Value>();
    let mut next = || events.next().and_then(Result::ok);
    let (Some(start), Some(begin), Some(end), Some(summary)) = (next(), next(), next(), next())
    else {
        return false;
    };
    let event = |v: &serde_json::Value, kind: &str, state: &str| {
        v.get("type").and_then(|s| s.as_str()) == Some(kind)
            && v.get("event").and_then(|s| s.as_str()) == Some(state)
    };
    event(&start, "suite", "started")
        && start.get("test_count").and_then(|n| n.as_u64()) == Some(1)
        && event(&begin, "test", "started")
        && begin.get("name").and_then(|s| s.as_str()) == Some(name)
        && event(&end, "test", "ok")
        && end.get("name").and_then(|s| s.as_str()) == Some(name)
        && event(&summary, "suite", "ok")
        && [("passed", 1), ("failed", 0), ("ignored", 0)]
            .iter()
            .all(|(key, count)| summary.get(key).and_then(|n| n.as_u64()) == Some(*count))
        && events.next().is_none()
}
