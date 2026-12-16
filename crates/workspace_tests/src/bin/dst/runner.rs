//! Require exact passing test names. Cargo accepts a filter matching zero tests.
use super::{CampaignMode, seedplan::Plan, waitsim};
use audit::{ALLOWED_IGNORED, REQUIRED};
use std::io::Write;
use std::{
    collections::BTreeSet,
    env,
    path::Path,
    process::{Command, Stdio},
};

const WORKSPACE: &str = "velvet-ballistics-workspace-tests";
const WORKFLOW: &str = "seeded_strict_workflow_replay_matches_uninterrupted";
const RUNTIME: &[&str] = &[
    "seeded_queue_and_warning_schedules",
    "virtual_time_matches_insertion_order_log",
    "seeded_aggregate_admission_history",
];
const RUNTIME_ARGS: &[&str] = &[
    "--test",
    "action_queue_dst",
    "--test",
    "timer_wheel_dst",
    "--test",
    "aggregate_admission_dst",
];
fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn revision() -> String {
    revision_from(|args| {
        Command::new("git")
            .current_dir(root())
            .args(args)
            .output()
            .ok()
            .filter(|x| x.status.success())
            .and_then(|x| String::from_utf8(x.stdout).ok())
    })
}

fn revision_from(git: impl Fn(&[&str]) -> Option<String>) -> String {
    let Some(head) = git(&["rev-parse", "--verify", "HEAD"]) else {
        return "unavailable".into();
    };
    let suffix = match git(&[
        "status",
        "--porcelain",
        "--untracked-files=normal",
        "--",
        "crates",
        "scripts",
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
        "rust-toolchain",
        "fuzz",
        ".cargo",
        ".moon",
        "specs",
        "verification",
    ]) {
        Some(s) if s.is_empty() => "",
        Some(_) => "-dirty",
        None => "-unknown",
    };
    format!("{}{suffix}", head.trim())
}

#[derive(Default)]
pub(crate) struct Passed(BTreeSet<String>);
impl Passed {
    pub(crate) fn record(&mut self, log: &str) {
        for line in log.lines() {
            if let Some(name) = line
                .strip_prefix("test ")
                .and_then(|v| v.strip_suffix(" ... ok"))
            {
                self.0.insert(name.to_string());
            }
        }
    }

    /// Accepts a reported path equal to `name` or ending in `::name`, never a substring.
    pub(crate) fn require(&self, name: &str) -> Result<(), String> {
        if self
            .0
            .iter()
            .any(|reported| audit::path_matches(reported, name))
        {
            Ok(())
        } else {
            Err(format!("missing passing simulation {name}"))
        }
    }
}

/// Environment shared by every cargo test group in a campaign.
pub(crate) fn base_env(seed: u64, cases: u64, workflows: u64) -> Vec<(&'static str, String)> {
    vec![
        ("VB_DST_SEED", seed.to_string()),
        ("VB_DST_CASES", cases.to_string()),
        ("VB_DST_WORKFLOW_CASES", workflows.to_string()),
        ("PROPTEST_RNG_SEED", seed.to_string()),
        ("PROPTEST_RNG_ALGORITHM", "cc".to_string()),
        ("PROPTEST_CASES", "256".to_string()),
    ]
}

/// Runs one cargo test group and returns its stdout. Failed groups echo the log to stderr.
pub(crate) fn run_group(
    package: &str,
    targets: &[&str],
    flags: &[&str],
    env: &[(&str, String)],
) -> Result<String, String> {
    let mut cmd = Command::new("cargo");
    cmd.current_dir(root())
        .args(["test", "--locked", "-p", package])
        .args(targets)
        .arg("--")
        .args(flags)
        .args(["--format", "pretty", "--color", "never", "--test-threads=2"])
        .stderr(Stdio::inherit());
    for (key, value) in env {
        cmd.env(key, value);
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    let log = String::from_utf8_lossy(&out.stdout).into_owned();
    let problem = if out.status.success() {
        audit::selection_problem(&log).or_else(|| audit::ignored_problem(&log, ALLOWED_IGNORED))
    } else {
        Some(format!("exited {}", out.status))
    };
    if let Some(problem) = problem {
        write!(std::io::stderr().lock(), "{log}").map_err(|e| e.to_string())?;
        return Err(format!(
            "cargo test {package} {targets:?} {flags:?}: {problem}"
        ));
    }
    Ok(log)
}

struct Campaign {
    seed: u64,
    cases: u64,
    workflows: u64,
    passed: Passed,
}
impl Campaign {
    fn test(&mut self, package: &str, targets: &[&str], flags: &[&str]) -> Result<(), String> {
        let env = base_env(self.seed, self.cases, self.workflows);
        let log = run_group(package, targets, flags, &env)?;
        write!(std::io::stdout().lock(), "{log}").map_err(|e| e.to_string())?;
        if package == "vb_core"
            && !log.contains(
                "test result: ok. 25 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;",
            )
        {
            return Err("expected all 25 aggregate usage cases to run".into());
        }
        self.passed.record(&log);
        Ok(())
    }
}

mod audit;
mod boundaries;

pub(super) fn campaign(plan: &Plan, mode: CampaignMode) -> Result<(), String> {
    let release = !matches!(mode, CampaignMode::Check);
    if let Some(problem) = audit::manifest_problem(REQUIRED) {
        return Err(problem);
    }
    let mut run = Campaign {
        seed: plan.runtime.base,
        cases: plan.runtime.count,
        workflows: plan.workflow.count,
        passed: Passed::default(),
    };
    if run.cases == 0 || run.workflows == 0 {
        return Err("both campaign streams require at least one case".into());
    }
    let start_revision = revision();
    let allow_dirty = env::var("VB_DST_ALLOW_DIRTY").as_deref() == Ok("1");
    audit::release_gate(release, &start_revision, allow_dirty)?;
    writeln!(
        std::io::stdout().lock(),
        "DST revision={start_revision} seed={} runtime_cases={} workflow_cases={}",
        run.seed,
        run.cases,
        run.workflows
    )
    .map_err(|e| e.to_string())?;
    run.test(
        WORKSPACE,
        &[
            "--bin",
            "dst",
            "--test=dst_races",
            "--test=dst_lostack",
            "--test=dst_ingress",
            "--test=runtime_fjall_pending_action_recovery",
        ],
        &[],
    )?;
    run.test("vb_core", &["--test", "aggregate_usage_dimensions"], &[])?;
    run.test("vb_runtime", RUNTIME_ARGS, &[])?;
    run.test(
        "vb_runtime",
        &["--lib"],
        &[
            "migrated_submission_checks_destination_capacity",
            "timer_dst_",
            "strict_restart_matrix_",
            "commit_boundary_census_",
            "retry_dst::",
            "await_deadline_tests::",
            "private_timer_registration_append_refusal_preserves_old_and_peer_then_retries_once",
        ],
    )?;
    let wait_sim = waitsim::step(run.seed, run.cases, &start_revision)?;
    write!(std::io::stdout().lock(), "{}", wait_sim.log).map_err(|e| e.to_string())?;
    writeln!(
        std::io::stdout().lock(),
        "wait-sim coverage {}",
        wait_sim.coverage
    )
    .map_err(|e| e.to_string())?;
    run.passed.record(&wait_sim.log);
    run.test("vb_storage", &["--test", "stale_batch"], &[])?;
    run.test(
        "vb_storage",
        &["--lib"],
        &["poisoned_writer_stops_both_flush_modes_before_staging_or_retirement"],
    )?;
    run.test("vb_storage", &["--lib"], &["_dst"])?;
    run.test(
        "vb_storage",
        &["--lib"],
        &[
            "journal::tests::persist_corrupt_snapshot_survives_reopen_and_fails_closed",
            "--exact",
        ],
    )?;
    for long in [
        "replay_survives_second_crash",
        "torn_tail::every_buffered_tail_prefix_recovers_whole_groups",
    ] {
        run.test(
            "vb_storage",
            &["--lib"],
            &[
                &format!("queue::writer::crash_dst::{long}"),
                "--ignored",
                "--exact",
            ],
        )?;
    }
    run.test(
        WORKSPACE,
        &[
            "--test",
            "vopr_deterministic_runtime_sim",
            "--test",
            "retry_tracker_differential",
            "--test",
            "vopr_deterministic_storage_sim",
            "--test",
            "runtime_strict_resume_crash_prefix",
        ],
        &[],
    )?;
    for name in REQUIRED.lines() {
        run.passed.require(name)?;
    }
    run.boundaries()?;
    if matches!(mode, CampaignMode::Verify) {
        audit::require_same_revision(&start_revision, &revision())?;
        worker::controls()?;
    }
    let count = run.passed.0.len();
    let line = audit::completion_line(release, &start_revision, &revision(), allow_dirty, count)?;
    writeln!(std::io::stdout().lock(), "{line}").map_err(|e| e.to_string())?;
    Ok(())
}

mod worker;
pub(super) use worker::worker;
#[test]
fn missing_ignored_and_lookalike_tests_fail_closed() {
    let mut passed = Passed::default();
    passed.record("test result: ok. 0 passed\ntest sentry ... ignored\ntest sentry_again ... ok");
    assert!(passed.require("sentry").is_err());
    passed.record("test sentry ... ok");
    assert!(passed.require("sentry").is_ok());
}
