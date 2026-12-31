use super::{Campaign, Passed, REQUIRED, RUNTIME_ARGS, WORKSPACE, audit, revision, root, worker};
use crate::{CampaignMode, control_binding, seedplan::Plan, waitsim, writer};
use std::{env, io::Write};

pub(crate) fn campaign(plan: &Plan, mode: CampaignMode) -> Result<(), String> {
    let release = !matches!(mode, CampaignMode::Check);
    let start_revision = revision();
    let allow_dirty = env::var("VB_DST_ALLOW_DIRTY").as_deref() == Ok("1");
    audit::release_gate(release, &start_revision, allow_dirty)?;
    control_binding::check(root())?;
    if matches!(mode, CampaignMode::Verify) {
        let queue = root().join("crates/vb_storage/src/queue");
        writer::check(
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
    run.test(WORKSPACE, &["--test=replay_exact_controls"], &[])?;
    for name in super::REPLAY_CONTROLS {
        run.passed.require_exact(name)?;
    }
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
            "--test=handled_failure_crash_matrix",
        ],
        &[],
    )?;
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
    for case in [
        "reserve_pair::cancelling_release_cannot_hide_reservation_overflow",
        "reserve_pair::capacity_failure_precedes_release_underflow",
    ] {
        run.passed.require_exact(case)?;
    }
    run.test(
        "vb_core",
        &["--lib"],
        &[
            "engine::signals::tests::drive_budget_replays_tlc_consumption",
            "engine::run_loop::tests::",
            "frame::slot_model::frame_slots_replay_tlc_edges",
            "frame::reuse_model::frame_reuse_replays_tlc_edges",
            "lane_rearm_replays_tlc_decisions",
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
            "terminal_commit_replays_tlc_commits",
            "delivery_model_replays_tlc_settlements",
            "tick_turns_replay_every_tlc_tick_on_a_real_shard",
            "tick_row_budget_replays_tlc_rows",
            "value_ledger_replays_tlc_rows",
            "shutdown_drain_replays_every_tlc_ending",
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
        &[
            "--test=stale_batch",
            "--test=frame_hydration_model",
            "--test=startup_discovery_replay",
        ],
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
            "--test",
            "recovery_cuts",
        ],
        &[],
    )?;
    run.test(
        "velvet-ballistics",
        &["--bin", "velvet-ballistics"],
        &[
            "ipc_restart_tests::ask_boundary::",
            "ipc_authority_replays_all_tlc_service_decisions",
            "startup_decisions_match_the_tlc_rows",
            "replay_accepts_exactly_the_histories_the_repeat_plan_produces",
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
            "accept_decisions_match_the_tlc_rows",
            "connection_decisions_match_the_tlc_rows",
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
    run.remainder()?;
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
