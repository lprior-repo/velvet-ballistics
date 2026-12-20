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
const REPLAY_CONTROLS: &[&str] = &[
    "replay_rejects_a_dropped_tla_action_mapping",
    "replay_rejects_effect_reordering_with_the_same_final_state",
];
pub(super) fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn revision() -> String {
    revision_from(root(), |args| {
        Command::new("git")
            .current_dir(root())
            .args(args)
            .output()
            .ok()
            .filter(|x| x.status.success())
            .and_then(|x| String::from_utf8(x.stdout).ok())
    })
}

fn revision_from(root: &Path, git: impl Fn(&[&str]) -> Option<String>) -> String {
    let Some(head) = git(&["rev-parse", "--verify", "HEAD"]) else {
        return "unavailable".into();
    };
    let head = head.trim();
    let status = git(&[
        "status",
        "--porcelain=v1",
        "-z",
        "--no-renames",
        "--untracked-files=all",
        "--",
        ".gitignore",
        ".gitattributes",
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
        "contracts",
        "verification",
    ]);
    match status.as_deref() {
        Some("") => head.to_owned(),
        Some(changes) => match dirty_digest(root, changes) {
            Some(digest) => format!("{head}-{digest}-dirty"),
            None => format!("{head}-unknown"),
        },
        None => format!("{head}-unknown"),
    }
}

fn dirty_digest(root: &Path, changes: &str) -> Option<blake3::Hash> {
    let mut hash = blake3::Hasher::new();
    for entry in changes.strip_suffix('\0')?.split('\0') {
        let name = entry.get(3..)?;
        if name.is_empty() || entry.as_bytes().get(2) != Some(&b' ') {
            return None;
        }
        hash.update(entry.as_bytes()).update(&[0]);
        let path = root.join(name);
        let meta = match path.symlink_metadata() {
            Ok(meta) if meta.is_file() => meta,
            Err(e)
                if e.kind() == std::io::ErrorKind::NotFound
                    && matches!(entry.get(..2), Some("D " | " D")) =>
            {
                hash.update(b"deleted");
                continue;
            }
            _ => return None,
        };
        let mut content = blake3::Hasher::new();
        content
            .update_reader(std::fs::File::open(path).ok()?)
            .ok()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            hash.update(&meta.permissions().mode().to_le_bytes());
        }
        hash.update(&meta.len().to_le_bytes())
            .update(content.finalize().as_bytes());
    }
    Some(hash.finalize())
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

    fn require_exact(&self, name: &str) -> Result<(), String> {
        if self.0.contains(name) {
            Ok(())
        } else {
            Err(format!("missing passing simulation {name}"))
        }
    }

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

pub(crate) fn run_group(
    package: &str,
    targets: &[&str],
    flags: &[&str],
    env: &[(&str, String)],
) -> Result<String, String> {
    let mut cmd = Command::new("cargo");
    cmd.current_dir(root())
        .env_remove("VB_DST_IPC_REPLAY")
        .env_remove("VB_DST_NETWORK_REPLAY")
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

pub(super) fn replay_controls() -> Result<(), String> {
    let log = run_group(WORKSPACE, &["--test=replay_exact_controls"], &[], &[])?;
    let mut passed = Passed::default();
    passed.record(&log);
    for name in REPLAY_CONTROLS {
        passed.require_exact(name)?;
    }
    write!(std::io::stdout().lock(), "{log}").map_err(|e| e.to_string())?;
    writeln!(
        std::io::stdout().lock(),
        "Verified unmapped-action rejection and reordered-effect rejection with unchanged final state"
    )
    .map_err(|e| e.to_string())
}

pub(super) fn inventory() -> Result<(), String> {
    super::control_binding::check(root())?;
    let replays = super::control_binding::engine::REPLAYS;
    let log = run_group("vb_runtime", &["--lib"], replays, &[])?;
    let mut passed = Passed::default();
    passed.record(&log);
    for name in replays {
        passed.require_exact(name)?;
    }
    write!(std::io::stdout().lock(), "{log}").map_err(|e| e.to_string())?;
    for (package, target, name) in [
        (
            "vb_core",
            "--lib",
            "engine::signals::tests::drive_budget_replays_tlc_consumption",
        ),
        (
            "vb_core",
            "--lib",
            "frame::slot_model::frame_slots_replay_tlc_edges",
        ),
        (
            "vb_core",
            "--lib",
            "frame::reuse_model::frame_reuse_replays_tlc_edges",
        ),
        (
            "vb_ipc",
            "--lib",
            "ingress::model::memory_ingress_replays_tlc_edges",
        ),
        (
            "vb_core",
            "--lib",
            "frame::tests_and_verification::tests::frame_accounting_replays_tlc_edges",
        ),
        (
            "vb_core",
            "--lib",
            "engine::step::tests_state::step_once_signal_maps_to_correct_state",
        ),
        (
            "vb_runtime",
            "--lib",
            "shard::lifecycle::tests::handle_ask_answer_batch_append_failures_leave_no_partial_rows",
        ),
        (
            WORKSPACE,
            "--test=dst_ingress",
            "durable::ipc_durability_replays_tlc_acknowledgements",
        ),
        (
            "vb_runtime",
            "--lib",
            "control_inventory_replays_every_tlc_state_operation",
        ),
        (
            "vb_storage",
            "--lib",
            "journal_projection_replays_all_events",
        ),
        (
            "vb_storage",
            "--lib",
            "codec::decode_model::journal_decode_replays_tlc_fault_pairs",
        ),
        (
            "vb_http",
            "--lib",
            "transport::body_model::http_body_replays_tlc_completions",
        ),
        ("vb_runtime", "--lib", "handler_rearm_replays_tlc_ownership"),
        (
            "vb_ipc",
            "--lib",
            "commands::header_model::header_model_replays_tlc_precedence",
        ),
        (
            "vb_ipc",
            "--lib",
            "server::dispatch_model::ipc_dispatch_replays_tlc_inputs",
        ),
        (
            "velvet-ballistics",
            "--test=lifecycle_integration",
            "journal_lifecycle_replays_every_tlc_row",
        ),
    ] {
        let log = run_group(package, &[target], &[name], &[])?;
        let mut passed = Passed::default();
        passed.record(&log);
        passed.require(name)?;
        write!(std::io::stdout().lock(), "{log}").map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub(super) fn replay_network(path: &Path) -> Result<(), String> {
    super::replay_exact::check_bindings(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/tla/LifecycleNetwork.tla"
        )),
        super::replay_exact::NETWORK_ACTION_BINDINGS,
    )?;
    replay_archive(
        path,
        "--test=dst_lifecycle_network",
        "network_archive_rejects_changed_durability_and_ack_order",
        "VB_DST_NETWORK_REPLAY",
    )
}

pub(super) fn replay_ipc(path: &Path) -> Result<(), String> {
    super::replay_exact::check_bindings(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/tla/IpcDurability.tla"
        )),
        super::replay_exact::IPC_ACTION_BINDINGS,
    )?;
    replay_archive(
        path,
        "--test=dst_ingress",
        "durable::ipc_durability_replays_tlc_acknowledgements",
        "VB_DST_IPC_REPLAY",
    )
}

fn replay_archive(path: &Path, target: &str, name: &str, key: &str) -> Result<(), String> {
    let file = path.canonicalize().map_err(|e| e.to_string())?;
    let path = file.to_str().ok_or("non-UTF8 network trace path")?;
    let log = run_group(
        WORKSPACE,
        &[target],
        &[name, "--exact"],
        &[(key, path.to_owned())],
    )?;
    let mut passed = Passed::default();
    passed.record(&log);
    passed.require_exact(name)?;
    write!(std::io::stdout().lock(), "{log}").map_err(|e| e.to_string())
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
            && targets.contains(&"--test=aggregate_usage_dimensions")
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
    let start_revision = revision();
    let allow_dirty = env::var("VB_DST_ALLOW_DIRTY").as_deref() == Ok("1");
    audit::release_gate(release, &start_revision, allow_dirty)?;
    super::control_binding::check(root())?;
    if matches!(mode, CampaignMode::Verify) {
        let queue = root().join("crates/vb_storage/src/queue");
        super::writer::check(
            &queue.join("mod.rs"),
            &queue.join("writer.rs"),
            &queue.join("writer/flush.rs"),
        )
        .map_err(|error| error.to_string())?;
    }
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
            "--test=dst_lifecycle_network",
            "--test=dst_ingress",
            "--test=runtime_fjall_pending_action_recovery",
            "--test=quality_labs_replay",
        ],
        &[],
    )?;
    run.test(WORKSPACE, &["--test=replay_exact_controls"], &[])?;
    run.test(
        "velvet-ballistics",
        &["--test", "lifecycle_integration"],
        &["journal_lifecycle_"],
    )?;
    run.test(
        "vb_core",
        &["--test=aggregate_usage_dimensions", "--test=taint_model"],
        &[],
    )?;
    run.test(
        "vb_core",
        &["--lib"],
        &[
            "engine::signals::tests::drive_budget_replays_tlc_consumption",
            "engine::run_loop::tests::",
            "frame::slot_model::frame_slots_replay_tlc_edges",
            "frame::reuse_model::frame_reuse_replays_tlc_edges",
            "engine::step::tests_state::step_once_signal_maps_to_correct_state",
            "frame::tests_and_verification::tests::checked_state_writes_only_change_the_requested_cell_on_success",
            "frame::tests_and_verification::tests::frame_accounting_replays_tlc_edges",
            "frame::tests_and_verification::tests::frame_new_slot_count_zero_creates_valid_frame_with_empty_slots",
        ],
    )?;
    run.test("vb_runtime", RUNTIME_ARGS, &[])?;
    run.test(
        "vb_runtime",
        &["--lib"],
        &["action_queue::unit_tests::action_queue_replays_tlc_edges", "--exact"],
    )?;
    run.test(
        "vb_runtime",
        &["--lib"],
        &[
            "migrated_submission_checks_destination_capacity",
            "ownership_model_replays_tlc_transfers",
            "scheduler_model_replays_tlc_queues",
            "attempt_model_replays_tlc_attempts",
            "journal_before_dispatch_replays_commit_cuts",
            "ticket_authority_replays_tlc_deliveries",
            "gate_lifecycle_model_replays_tlc_decisions",
            "action_boundary_model_replays_tlc_effects",
            "retry_failure_model_replays_tlc_decisions",
            "submission_model_replays_tlc_commands",
            "quota_model_replays_tlc_ledger",
            "last_global_units_have_one_winner",
            "timer_custody_replays_tlc_migration",
            "admission_ack_replays_tlc_outcomes",
            "resume_model_replays_tlc_journal_outcomes",
            "registered_model_replays_tlc_receipts",
            "owned_activation_replays_tlc_prefixes",
            "handler_rearm_replays_tlc_ownership",
            "_drive_replays_tlc_edges",
            "recover_command_replays_tlc_outcomes",
            "timer_dst_",
            "strict_restart_matrix_",
            "control_inventory_replays_every_tlc_state_operation",
            "terminal_model_replays_tlc_stop_outcomes",
            "cancel_kill_append_refusal_preserves_ticket_and_retained_identity",
            "recovery_inventory_replays_every_tlc_",
            "handle_ask_answer_batch_append_failures_leave_no_partial_rows",
            "commit_boundary_census_",
            "retry_dst::",
            "await_deadline_tests::",
            "private_timer_registration_append_refusal_preserves_old_and_peer_then_retries_once",
        ],
    )?;
    run.test(
        WORKSPACE,
        &["--test=vb_7x0ol_probe_registered_executor"],
        &[
            "runtime_parity::cold_reopen_reads_durable_receipt_without_new_effect",
            "--exact",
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
    run.test(
        "vb_storage",
        &["--test=stale_batch", "--test=frame_hydration_model"],
        &[],
    )?;
    run.test(
        "vb_storage",
        &["--lib"],
        &[
            "queue::writer::queue_failure_tests::",
            "recovery_replay_model_compares_all_tlc_prefixes",
            "journal_projection_replays_all_events",
            "codec::decode_model::journal_decode_replays_tlc_fault_pairs",
            "snapshot_tail_matches_full_journal",
        ],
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
    run.test(
        "velvet-ballistics",
        &["--bin", "velvet-ballistics"],
        &[
            "ipc_restart_tests::ask_boundary::",
            "ipc_authority_replays_all_tlc_service_decisions",
        ],
    )?;
    run.test(
        "velvet-ballistics",
        &["--test", "cli_integration"],
        &[
            "public_answer_cli_",
            "public_cancel_cli_",
            "public_incident_cli_",
        ],
    )?;
    run.test(
        "vb_ipc",
        &["--lib"],
        &[
            "ask_boundary_wire_tags_and_field_order_are_stable",
            "reactor_model_replays_tlc_io",
            "header_model_replays_tlc_precedence",
            "ipc_dispatch_replays_tlc_inputs",
            "ingress::model::memory_ingress_replays_tlc_edges",
        ],
    )?;
    run.test(
        WORKSPACE,
        &["--test", "shipping_suspension_recovery"],
        &[
            "ask::recovered_open_ask_keeps_its_ticket_and_the_answer_completes_the_run",
            "--exact",
        ],
    )?;
    run.test(
        WORKSPACE,
        &["--test", "shipping_nested_effects"],
        &["repeat_retry_handler::"],
    )?;
    run.test(
        WORKSPACE,
        &["--test", "shipping_ipc_command_behaviors"],
        &["action_authority::"],
    )?;
    run.test(
        "vb_http",
        &["--lib"],
        &[
            "transport::body_model::http_body_replays_tlc_completions",
            "transport::tests::body_framing_and_encoding_failures_remain_typed",
        ],
    )?;
    for name in REQUIRED.lines() {
        run.passed.require_exact(name)?;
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
    passed.record("test unrelated::sentry ... ok");
    assert!(passed.require_exact("sentry").is_err());
    passed.record("test sentry ... ok");
    assert!(passed.require("sentry").is_ok());
}
