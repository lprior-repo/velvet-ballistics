mod format;
#[cfg(test)]
mod tests;

pub(crate) use format::{parse_trace, show};

use crate::runner::{self, Passed};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const GROUP: &str = "wait_sim_dst";
const NAMES: [&str; 15] = [
    "runtime::tests::scenarios::repeated_timer_dst::wait_sim_dst::wait_sim_dst_seeded_histories_match_reference",
    "runtime::tests::scenarios::repeated_timer_dst::wait_sim_dst::wait_sim_dst_identical_seeds_reproduce_history",
    "runtime::tests::scenarios::repeated_timer_dst::wait_sim_dst::wait_sim_dst_exhaustive_short_schedules",
    "runtime::tests::scenarios::repeated_timer_dst::wait_sim_dst::wait_sim_dst_replays_regression_traces",
    "runtime::tests::scenarios::repeated_timer_dst::wait_sim_dst::wait_sim_dst_reducer_keeps_first_divergence",
    "runtime::tests::scenarios::repeated_timer_dst::wait_sim_dst::wait_sim_dst_agrees_with_strict_timer_model",
    "runtime::tests::scenarios::repeated_timer_dst::wait_sim_dst::wait_sim_dst_agrees_with_wait_recovery_model",
    "runtime::tests::scenarios::repeated_timer_dst::wait_sim_dst::wait_sim_dst_model_invariants_hold_on_all_reachable_states",
    "runtime::tests::scenarios::repeated_timer_dst::wait_sim_dst::wait_sim_dst_sequence_codes_enumerate_all_ops",
    "runtime::tests::scenarios::repeated_timer_dst::wait_sim_dst::wait_sim_dst_trace_parser_rejects_malformed_input",
    "runtime::tests::scenarios::repeated_timer_dst::wait_sim_dst::wait_sim_dst_trace_parser_round_trips_regression_format",
    "runtime::tests::scenarios::repeated_timer_dst::wait_sim_dst::two_run_wait_sim_invariants_hold_after_every_random_operation",
    "runtime::tests::scenarios::repeated_timer_dst::wait_sim_dst::two_run_wait_sim_covers_real_runtime_operations",
    "runtime::tests::scenarios::repeated_timer_dst::wait_sim_dst::two_run_wait_sim_covers_bound_gate",
    "runtime::tests::scenarios::repeated_timer_dst::wait_sim_dst::two_run_wait_sim_planted_terminal_gate_bug_is_caught",
];
const REPLAY_NAME: &str = "runtime::tests::scenarios::repeated_timer_dst::wait_sim_dst::wait_sim_dst_replays_regression_traces";
const REPLAY_FILTER: &str = "wait_sim_dst::wait_sim_dst_replays_regression_traces";
const MAX_SEEDS: u64 = 4096;
const DEEP_SEEDS: u64 = 128;
const TRANSITIONS: u64 = 1_064;
const FAULT_CLASSES: u64 = 11;
const COVERAGE_FILE: &str = "wait-sim-coverage.txt";
const FAILURE_PREFIX: &str = "wait-sim-failure-";
const COVERAGE_LIMIT: u64 = 512;
const TRACE_LIMIT: u64 = 64 * 1024;

pub(crate) struct Evidence {
    pub(crate) log: String,
    pub(crate) coverage: String,
}

pub(crate) fn step(seed: u64, cases: u64, revision: &str) -> Result<Evidence, String> {
    let parent = std::env::var_os("VB_DST_ARTIFACT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    run_in_artifacts(&parent, cases, |artifacts| {
        let env = [
            ("VB_DST_SEED", seed.to_string()),
            ("VB_DST_CASES", cases.to_string()),
            ("VB_DST_REVISION", revision.to_string()),
            ("VB_DST_EXHAUSTIVE_DEPTH", "3".to_owned()),
            ("VB_DST_ARTIFACT_DIR", artifacts.to_string()),
        ];
        runner::run_group("vb_runtime", &["--lib"], &[GROUP], &env)
    })
}

fn run_in_artifacts(
    parent: &Path,
    cases: u64,
    run: impl FnOnce(&str) -> Result<String, String>,
) -> Result<Evidence, String> {
    let parent = std::path::absolute(parent)
        .map_err(|e| format!("wait-sim artifact directory {}: {e}", parent.display()))?;
    let dir = fs::create_dir_all(&parent)
        .and_then(|()| {
            tempfile::Builder::new()
                .prefix("wait-sim-")
                .tempdir_in(&parent)
        })
        .map_err(|e| format!("wait-sim artifacts under {}: {e}", parent.display()))?;
    let path = dir.path().to_str().ok_or("non-UTF8 wait-sim directory")?;
    let result = run(path).and_then(|log| validate_group(dir.path(), cases, log));
    result.map_err(|error| {
        let retained = dir.keep();
        format!(
            "{error}\nwait-sim artifacts retained at {}",
            retained.display()
        )
    })
}

fn validate_group(dir: &Path, cases: u64, log: String) -> Result<Evidence, String> {
    let mut passed = Passed::default();
    passed.record(&log);
    for name in NAMES {
        passed.require(name)?;
    }
    let coverage = validate_dir(dir, cases)?;
    Ok(Evidence { log, coverage })
}

pub(crate) fn validate_dir(dir: &Path, cases: u64) -> Result<String, String> {
    let mut coverage = None;
    let mut failures = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("wait-sim artifacts: {e}"))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let file_name = entry.file_name();
        let file_name = file_name
            .to_str()
            .ok_or("non-UTF8 wait-sim artifact name")?;
        if file_name == COVERAGE_FILE {
            coverage = Some(entry.path());
        } else if file_name.starts_with(FAILURE_PREFIX) {
            failures.push(entry.path());
        }
    }
    failures.sort();
    if let Some(first) = failures.first() {
        return Err(failure_report(first));
    }
    let path = coverage.ok_or("wait-sim coverage file is missing")?;
    let text = read_limited(&path, COVERAGE_LIMIT)?;
    let parsed = format::parse_coverage(&text)?;
    let want = cases.min(MAX_SEEDS);
    if parsed.seeds != want {
        return Err(format!(
            "wait-sim covered {} seeds, expected {want}",
            parsed.seeds
        ));
    }
    if parsed.ops == 0 {
        return Err("wait-sim executed no operations".into());
    }
    for (label, ratio, expected) in [
        ("transitions", &parsed.transitions, TRANSITIONS),
        ("faults", &parsed.faults, FAULT_CLASSES),
    ] {
        if ratio.total != expected {
            return Err(format!(
                "wait-sim {label} total {}, expected {expected}",
                ratio.total
            ));
        }
        if want >= DEEP_SEEDS && ratio.hit != expected {
            return Err(format!(
                "wait-sim {label} coverage {}/{} is incomplete",
                ratio.hit, ratio.total
            ));
        }
    }
    Ok(text.trim_end_matches('\n').to_string())
}

fn failure_report(path: &Path) -> String {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("wait-sim failure");
    let text = match read_limited(path, TRACE_LIMIT) {
        Ok(text) => text,
        Err(e) => return format!("{name}: {e}"),
    };
    write!(std::io::stderr().lock(), "{text}").unwrap_or_default();
    match parse_trace(&text) {
        Ok(trace) => format!(
            "wait-sim failed for seed {} at divergence index {}: {} ({name})",
            trace.seed, trace.divergence.index, trace.divergence.reason
        ),
        Err(e) => format!("{name} is not a valid wait-sim failure trace: {e}"),
    }
}

fn read_limited(path: &Path, limit: u64) -> Result<String, String> {
    let bad = |e: std::io::Error| format!("{}: {e}", path.display());
    let mut text = String::new();
    fs::File::open(path)
        .map_err(bad)?
        .take(limit.saturating_add(1))
        .read_to_string(&mut text)
        .map_err(bad)?;
    if !u64::try_from(text.len()).is_ok_and(|size| size <= limit) {
        return Err(format!("{} exceeds {limit} bytes", path.display()));
    }
    Ok(text)
}

pub(crate) fn replay(path: &Path, fixed: bool) -> Result<String, String> {
    let text = read_limited(path, TRACE_LIMIT)?;
    parse_trace(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let absolute = fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let absolute = absolute.to_str().ok_or("non-UTF8 trace path")?.to_string();
    let log = runner::run_group(
        "vb_runtime",
        &["--lib"],
        &[REPLAY_FILTER],
        &[
            ("VB_DST_SIM_TRACE", absolute),
            (
                "VB_DST_SIM_MODE",
                if fixed { "fixed" } else { "exact" }.into(),
            ),
        ],
    )?;
    let mut passed = Passed::default();
    passed.record(&log);
    passed.require(REPLAY_NAME)?;
    Ok(log)
}

pub(crate) fn show_file(path: &Path) -> Result<String, String> {
    let text = read_limited(path, TRACE_LIMIT)?;
    let trace = parse_trace(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(show(&trace))
}
