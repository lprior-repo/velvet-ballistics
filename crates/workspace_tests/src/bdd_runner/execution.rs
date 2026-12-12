use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use super::{
    BddRunnerError, BddScenarioResult, BddScenarioStatus, BddSuiteResult, ExecutorContext,
    cargo_not_run_marker, find_workspace_root,
};

pub fn discover_scenario_files(root: &Path) -> Result<Vec<std::path::PathBuf>, BddRunnerError> {
    let mut paths = Vec::new();
    discover_scenario_files_impl(root, &mut paths)?;
    if paths.is_empty() {
        return Err(BddRunnerError::DiscoveryFailed {
            path: root.display().to_string(),
        });
    }
    Ok(paths)
}

fn discover_scenario_files_impl(
    dir: &Path,
    out: &mut Vec<std::path::PathBuf>,
) -> Result<(), BddRunnerError> {
    let entries = std::fs::read_dir(dir).map_err(|e| BddRunnerError::DiscoveryFailed {
        path: format!("{}: {}", dir.display(), e),
    })?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            discover_scenario_files_impl(&path, out)?;
        } else if let Some(name) = path.file_name().and_then(|n| n.to_str())
            && (name.starts_with("bdd_") || name.ends_with("_bdd.rs") || name.contains("_bdd_"))
        {
            out.push(path);
        }
    }
    Ok(())
}

pub fn run_bdd_suite() -> Result<BddSuiteResult, BddRunnerError> {
    let workspace_root = find_workspace_root()?;
    let scenarios_path = workspace_root.join("crates/workspace_tests/tests");
    let cli_scenarios_path = workspace_root.join("crates/velvet_ballistics/tests");

    let mut all_results: Vec<BddScenarioResult> = Vec::new();

    if scenarios_path.exists() {
        let paths = discover_scenario_files(&scenarios_path)?;
        for path in paths {
            let results = run_bdd_scenario_file(&path)?;
            all_results.extend(results);
        }
    }

    if cli_scenarios_path.exists() {
        let paths = discover_scenario_files(&cli_scenarios_path)?;
        for path in paths {
            let results = run_bdd_scenario_file(&path)?;
            all_results.extend(results);
        }
    }

    let total = all_results.len();
    let passed = all_results
        .iter()
        .filter(|r| r.status == BddScenarioStatus::Passed)
        .count();
    let failed = all_results
        .iter()
        .filter(|r| r.status == BddScenarioStatus::Failed)
        .count();
    let not_run = all_results
        .iter()
        .filter(|r| r.status == BddScenarioStatus::NotRun)
        .count();

    let suite_result = BddSuiteResult {
        total,
        passed,
        failed,
        not_run,
        scenarios: all_results,
        executor_context: ExecutorContext {
            agent: "vb-oewy-bdd-runner".to_string(),
            timestamp_secs: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
            machine: "unknown".to_string(),
        },
        linked_bead_id: "vb-oewy".to_string(),
    };

    Ok(suite_result)
}

pub fn run_bdd_scenario_file(path: &Path) -> Result<Vec<BddScenarioResult>, BddRunnerError> {
    let workspace_root = find_workspace_root()?;
    let file_stem =
        path.file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| BddRunnerError::ParseFailed {
                detail: format!("invalid file stem: {:?}", path),
            })?;

    let output = Command::new("cargo")
        .current_dir(&workspace_root)
        .args(["test", "--test", file_stem, "--", "--nocapture"])
        .output()
        .map_err(|_e| BddRunnerError::ExecutionFailed { exit_code: -1 })?;

    let exit_code = output.status.code().unwrap_or(-1);
    parse_test_output(&output.stdout, &output.stderr, exit_code, file_stem)
}

fn parse_test_output(
    stdout: &[u8],
    stderr: &[u8],
    exit_code: i32,
    test_file: &str,
) -> Result<Vec<BddScenarioResult>, BddRunnerError> {
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(stdout),
        String::from_utf8_lossy(stderr)
    );

    let mut results = Vec::new();

    for line in combined.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("test ")
            && (trimmed.contains(" ... ")
                || trimmed.contains(" ok")
                || trimmed.contains(" FAILED")
                || trimmed.contains(cargo_not_run_marker()))
            && let Some(result) = parse_test_line(trimmed)
        {
            results.push(result);
        }
    }

    if results.is_empty() && !combined.is_empty() {
        results.push(BddScenarioResult {
            scenario_id: format!("{}-unknown", test_file),
            test_name: test_file.to_string(),
            status: if exit_code == 0 {
                BddScenarioStatus::Passed
            } else {
                BddScenarioStatus::Failed
            },
            duration_ms: 0,
            error: if exit_code != 0 {
                Some(format!("exit code: {}", exit_code))
            } else {
                None
            },
        });
    }

    Ok(results)
}

fn parse_test_line(line: &str) -> Option<BddScenarioResult> {
    let test_prefix = "test ";
    let after_prefix = line.strip_prefix(test_prefix)?;
    let (test_name_raw, status_part) = after_prefix.split_once(" ... ")?;

    let test_name = test_name_raw.replace("::", "_");
    let status = if status_part.contains("ok") && !status_part.contains("FAILED") {
        BddScenarioStatus::Passed
    } else if status_part.contains("FAILED") {
        BddScenarioStatus::Failed
    } else if status_part.contains(cargo_not_run_marker()) {
        BddScenarioStatus::NotRun
    } else {
        BddScenarioStatus::Failed
    };

    let error = if status == BddScenarioStatus::Failed {
        Some(format!("test {}: assertion failed or panicked", test_name))
    } else {
        None
    };

    Some(BddScenarioResult {
        scenario_id: format!("VB-BDD-{}", test_name.to_uppercase().replace(" ", "-")),
        test_name: test_name.to_string(),
        status,
        duration_ms: 0,
        error,
    })
}
