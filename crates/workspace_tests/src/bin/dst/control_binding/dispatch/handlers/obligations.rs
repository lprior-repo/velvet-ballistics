use super::Method;
use std::collections::BTreeMap;

pub(super) fn check_schedule(methods: &BTreeMap<String, Method>) -> Result<(), String> {
    for (name, effects) in [
        (
            "resume_and_drive",
            "append_resumed_event__try__drive_run__observe_resume_drive_result__try__Resumed__ResumeResult__Ok",
        ),
        ("apply_awaiting_action", "commit_awaiting_action"),
        (
            "commit_awaiting_action",
            "prepare_fenced_action_ticket__BeforeCommit__map_err__try__prepare_awaiting_action__BeforeCommit__map_err__try__commit_awaiting_action_plan",
        ),
        (
            "commit_awaiting_action_plan",
            concat!(
                "if__var_self__var_state__mut_ref__var_journal_events__ref__",
                "charge_drive_journal_bytes__var_DriveApplyFailure__var_BeforeCommit__map_err__try__not__then__",
                "fail_run_on_journal_budget__return__end__append_journal_event_batch__BeforeCommit__map_err__try__publish_awaiting_action_plan"
            ),
        ),
        (
            "publish_awaiting_action_plan",
            concat!(
                "restore__count_issue__push_trace_events__ActionScheduled__push__executed__add_executed_step_delta__",
                "publish_awaiting_action_state__AfterCommit__map_err__try__pending_action_insert__AfterCommit__map_err__try__",
                "clear_matching_action_timer__AwaitAction__apply__AfterCommit__map_err"
            ),
        ),
    ] {
        let actual = methods
            .get(name)
            .ok_or_else(|| format!("missing handler {name}"))?;
        if actual.controls != effects {
            return Err(format!(
                "unbound order of effects in {name}: {}",
                actual.controls
            ));
        }
    }
    if !include_str!("../../../required.txt").lines().any(|name| name == "runtime::tests::scenarios::attempt_model::journal_before_dispatch_replays_commit_cuts") {
        return Err("missing JournalBeforeDispatch replay".into());
    }
    Ok(())
}

pub(super) fn obligation(
    command: &str,
    method: &str,
) -> Result<(&'static str, &'static str), String> {
    if command == "IpcCancel" || method == "deliver_bound_gate_decision" {
        return Ok(("DeliverySettlement", super::super::settlement::REPLAY));
    }
    Ok(match command {
        "Submit"
        | "SubmitPrePersisted"
        | "SubmitTenantScoped"
        | "SubmitWithLifetimeCap"
        | "SubmitWithContracts"
        | "SubmitWithInputs"
        | "SubmitWithInputsAndContracts"
        | "SubmitTenantWithInputsAndContracts" => (
            "SubmissionCommands",
            "runtime::tests::scenarios::submission_model::submission_model_replays_tlc_commands",
        ),
        "OpenGate"
        | "OpenBoundGate"
        | "SubmitGateDecision"
        | "SubmitBoundGateDecision"
        | "EscalateGate"
        | "EscalateBoundGate" => (
            "GateLifecycle",
            "runtime::tests::scenarios::gate_lifecycle_model::gate_lifecycle_model_replays_tlc_decisions",
        ),
        "ActionCompleted" | "IpcActionCompleted" | "ActionCompletedLegacy" => (
            "ActionBoundary",
            "runtime::tests::scenarios::action_boundary_model::action_boundary_model_replays_tlc_effects",
        ),
        "RegisteredActionCompleted" => (
            "RegisteredDelivery",
            "shard::lifecycle::tests::registered_model::registered_model_replays_tlc_receipts",
        ),
        "ActionFailed" | "RuntimeActionFailed" | "IpcActionFailed" => (
            "RetryFSM",
            "runtime::tests::scenarios::retry_failure_model::retry_failure_model_replays_tlc_decisions",
        ),
        "AskAnswered" | "IpcAskAnswered" => (
            "AskCommit",
            "shard::lifecycle::tests::handle_ask_answer_batch_append_failures_leave_no_partial_rows",
        ),
        "ActivateOwnedSubmission" => (
            "OwnedActivation",
            "runtime::tests::scenarios::owned_activation_model::owned_activation_replays_tlc_prefixes",
        ),
        "Recover" => (
            "RecoverCommand",
            "shard::lifecycle::tests::recover_command_model::recover_command_replays_tlc_outcomes",
        ),
        "Resume" => (
            "ResumeBoundary",
            "shard::lifecycle::tests::resume_model::resume_model_replays_tlc_journal_outcomes",
        ),
        "TimerFired" => (
            "WaitRecovery",
            "runtime::tests::scenarios::repeated_timer_dst::repeated_timer_dst_replays_every_tlc_edge",
        ),
        "Cancel" | "Kill" => (
            "TerminalCommands",
            "shard::lifecycle::tests::terminal_model::terminal_model_replays_tlc_stop_outcomes",
        ),
        "Inspect" | "Shutdown" => (
            "ShardScheduler",
            "runtime::scheduler_model::scheduler_model_replays_tlc_queues",
        ),
        _ => return Err(format!("unbound command: {command}")),
    })
}
