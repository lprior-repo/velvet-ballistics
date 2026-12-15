//! Require exact passing test names. Cargo accepts a filter matching zero tests.
use super::seedplan::Plan;
use std::io::Write;
use std::{
    collections::BTreeSet,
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
    let git = |args: &[&str]| {
        Command::new("git")
            .current_dir(root())
            .args(args)
            .output()
            .ok()
            .filter(|x| x.status.success())
            .and_then(|x| String::from_utf8(x.stdout).ok())
    };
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
struct Passed(BTreeSet<String>);
impl Passed {
    fn record(&mut self, log: &str) {
        for line in log.lines() {
            if let Some(name) = line
                .strip_prefix("test ")
                .and_then(|v| v.strip_suffix(" ... ok"))
            {
                self.0.insert(name.to_string());
            }
        }
    }

    fn require(&self, name: &str) -> Result<(), String> {
        if self.0.contains(name) {
            Ok(())
        } else {
            Err(format!("missing passing simulation {name}"))
        }
    }
}

struct Campaign {
    seed: u64,
    cases: u64,
    workflows: u64,
    passed: Passed,
}
impl Campaign {
    fn test(&mut self, package: &str, targets: &[&str], flags: &[&str]) -> Result<(), String> {
        let out = Command::new("cargo")
            .current_dir(root())
            .args(["test", "--locked", "-p", package])
            .args(targets)
            .arg("--")
            .args(flags)
            .args(["--format", "pretty", "--color", "never", "--test-threads=2"])
            .env("VB_DST_SEED", self.seed.to_string())
            .env("VB_DST_CASES", self.cases.to_string())
            .env("VB_DST_WORKFLOW_CASES", self.workflows.to_string())
            .env("PROPTEST_RNG_SEED", self.seed.to_string())
            .env("PROPTEST_RNG_ALGORITHM", "cc")
            .env("PROPTEST_CASES", "256")
            .stderr(Stdio::inherit())
            .output()
            .map_err(|e| e.to_string())?;
        let log = String::from_utf8_lossy(&out.stdout);
        write!(std::io::stdout().lock(), "{log}").map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(format!(
                "cargo test {package} {targets:?} {flags:?} exited {}",
                out.status
            ));
        }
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

    fn boundaries(&mut self) -> Result<(), String> {
        for (package, target, name) in [
            (
                "vb_yaml",
                "",
                "yaml_profile::profile_tests::duplicate_nested_key_exact",
            ),
            (
                "vb_expr",
                "helper_boundary_recovery",
                "has_rejects_dangling_key_in_direct_and_bytecode_apis",
            ),
            (
                "vb_compile",
                "digest_ask_determinism",
                "canonical_digest_is_deterministic_when_called_multiple_times_with_ask_and_timeout",
            ),
            (
                "vb_validate",
                "concurrent_gate_recovery",
                "gate_11_rejects_join_owned_by_wrong_start",
            ),
            (
                "vb_http",
                "",
                "decode::syntax_tests::target_duplicates_are_detected_after_key_escape_decoding_regardless_of_type",
            ),
            (
                "vb_ipc",
                "",
                "server::impl_tests::partial_write_exact::handle_writable_preserves_exact_bytes_after_positive_partial_progress",
            ),
            (
                "velvet-ballistics",
                "ipc_process_crash_recovery",
                "real_ipc_process_recovers_untimed_ask_after_sigkill",
            ),
            (
                "velvet-ballistics-fuzz",
                "proptest_roundtrip_determinism",
                "proptest_journal_event_roundtrip",
            ),
        ] {
            if target.is_empty() {
                self.test(package, &["--lib"], &[name, "--exact"])?;
            } else {
                self.test(package, &["--test", target], &[])?;
            }
            self.passed.require(name)?;
            if package == "velvet-ballistics-fuzz" {
                self.passed.require("proptest_step_started_roundtrip")?;
            }
        }
        Ok(())
    }
}
pub(super) fn campaign(plan: &Plan) -> Result<(), String> {
    let mut run = Campaign {
        seed: plan.runtime.base,
        cases: plan.runtime.count,
        workflows: plan.workflow.count,
        passed: Passed::default(),
    };
    if run.cases == 0 || run.workflows == 0 {
        return Err("both campaign streams require at least one case".into());
    }
    writeln!(
        std::io::stdout().lock(),
        "DST revision={} seed={} runtime_cases={} workflow_cases={}",
        revision(),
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
            "--test",
            "dst_races",
            "--test",
            "dst_lostack",
        ],
        &[],
    )?;
    run.test("vb_core", &["--test", "aggregate_usage_dimensions"], &[])?;
    run.test("vb_runtime", RUNTIME_ARGS, &[])?;
    run.test(
        "vb_runtime",
        &["--lib"],
        &["migrated_submission_checks_destination_capacity"],
    )?;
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
    for name in include_str!("required.txt").lines() {
        run.passed.require(name)?;
    }
    run.boundaries()?;
    writeln!(
        std::io::stdout().lock(),
        "DST complete, {} distinct passing tests",
        run.passed.0.len()
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

mod worker;
pub(super) use worker::{controls, worker};
#[test]
fn missing_ignored_and_lookalike_tests_fail_closed() {
    let mut passed = Passed::default();
    passed.record("test result: ok. 0 passed\ntest sentry ... ignored\ntest sentry_again ... ok");
    assert!(passed.require("sentry").is_err());
    passed.record("test sentry ... ok");
    assert!(passed.require("sentry").is_ok());
}
