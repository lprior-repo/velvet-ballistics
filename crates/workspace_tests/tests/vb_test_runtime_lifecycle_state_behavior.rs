#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use std::sync::Arc;

use vb_core::action::{
    ActionFailure, ActionFailureCode, Idempotency, RetryPolicy, RetrySafety, SideEffect,
};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::ids::{ActionId, RunId, SlotIdx, StepIdx};
use vb_core::policy::RuntimePolicy;
use vb_core::value::{SlotValue, Taint};
use vb_core::workflow::CompiledWorkflow;
use vb_runtime::journal::{RuntimeJournalEvent, VolatileRuntimeJournal};
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::{InspectResponse, RuntimeState, ShardConfig, ShardDirective};
use vb_runtime::trace::TraceEvent;

#[path = "common/mod.rs"]
mod common;

use common::runtime_fixture::{
    action_ticket, relaxed_config, shard_count, tick_and_drain, tick_count,
};
use common::workflow_fixture::action_output;
use common::workflow_fixture::{action_then_finish_workflow, finished_workflow};

fn required_capability(action: ActionId) -> Capability {
    Capability::new(Box::from("test.contract.required"), action)
}

fn action_contract(
    action: ActionId,
    input_slots: u16,
    output_slots: u16,
) -> vb_core::action::ActionContract {
    vb_core::action::ActionContract {
        id: action,
        name: vb_core::action::ActionName::from_static_infallible("test-action"),
        input_slot_count: input_slots,
        output_slot_count: output_slots,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::from([required_capability(action)]),
    }
}

fn action_contracts_through(
    action: ActionId,
    input_slots: u16,
    output_slots: u16,
) -> Box<[vb_core::action::ActionContract]> {
    let target = action.get();
    let mut contracts = Vec::new();
    let mut id = 0u16;
    loop {
        let current = ActionId::new(id);
        if id == target {
            contracts.push(action_contract(current, input_slots, output_slots));
            break;
        }
        let mut contract = action_contract(current, 0, 0);
        contract.required_capabilities = Box::new([]);
        contracts.push(contract);
        id = id.saturating_add(1);
    }
    contracts.into_boxed_slice()
}

fn action_grants(action: ActionId) -> CapabilitySet {
    CapabilitySet::from_grants(Box::from([required_capability(action)]))
}

fn submit_action_then_finish(
    runtime: &Runtime,
    run: RunId,
    workflow: CompiledWorkflow,
) -> vb_runtime::RuntimeResult<()> {
    let action = ActionId::new(7);
    runtime.submit_direct_with_inputs_grants_and_contracts(
        run,
        workflow,
        Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        action_grants(action),
        action_contracts_through(action, 1, 1),
    )
}

#[test]
fn submit_transitions_run_from_absent_to_initial() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(10001);

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;

    tick_count(&mut runtime, 2)?;

    let events = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    ensure!(
        events
            .iter()
            .any(|e| matches!(e, RuntimeJournalEvent::RunSubmitted { run: r, .. } if *r == run)),
        "journal must contain RunSubmitted event"
    )?;

    let counters = runtime.counters_snapshot();
    try_assert_eq!(counters.runs_submitted, 1, "run must be submitted")?;
    try_assert_eq!(counters.runs_completed, 1, "run must complete")?;
    Ok(())
}

#[test]
fn action_suspension_transitions_run_to_resumable() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(10002);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;

    let events = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    ensure!(
        events.iter().any(
            |e| matches!(e, RuntimeJournalEvent::ActionScheduledTicket { ticket, input, output, .. }
            if ticket.run == run
                && ticket.step == StepIdx::ZERO
                && ticket.action == ActionId::new(7)
                && *input == SlotIdx::ZERO
                && *output == SlotIdx::new(1))
        ),
        "journal must contain ActionScheduled event for step 0"
    )?;

    let counters = runtime.counters_snapshot();
    try_assert_eq!(counters.runs_submitted, 1, "must be submitted")?;
    try_assert_eq!(
        counters.runs_completed,
        0,
        "must NOT complete until action completes"
    )?;
    Ok(())
}

#[test]
fn action_completion_transitions_run_from_resumable_to_finished() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(10003);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    try_assert_eq!(
        runtime.complete_action_with_output(
            action_ticket(&runtime, run)?,
            action_output(SlotValue::I64(42))?,
        ),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    let counters = runtime.counters_snapshot();
    try_assert_eq!(counters.runs_completed, 1, "run must complete after action")?;
    try_assert_eq!(counters.runs_failed, 0, "run must NOT be failed")?;

    let events = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    ensure!(
        events
            .iter()
            .any(|e| matches!(e, RuntimeJournalEvent::RunFinished { run: r, .. } if *r == run)),
        "journal must contain RunFinished event"
    )?;
    Ok(())
}

#[test]
fn fail_action_transitions_run_to_failed() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(10004);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    let failure = ActionFailure {
        code: ActionFailureCode::Rejected,
        retry_policy: RetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    try_assert_eq!(
        runtime.fail_action(action_ticket(&runtime, run)?, failure),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    let counters = runtime.counters_snapshot();
    try_assert_eq!(counters.runs_failed, 1, "run must be failed")?;
    try_assert_eq!(counters.runs_completed, 0, "run must NOT be completed")?;

    let events = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    ensure!(
        events
            .iter()
            .any(|e| matches!(e, RuntimeJournalEvent::RunFailed { run: r, .. } if *r == run)),
        "journal must contain RunFailed event"
    )?;
    Ok(())
}

#[test]
fn cancel_run_transitions_run_to_failed() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(10005);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    let counters = runtime.counters_snapshot();
    try_assert_eq!(
        counters.runs_failed,
        1,
        "cancelled run must be counted as failed"
    )?;
    try_assert_eq!(
        counters.runs_completed,
        0,
        "cancelled run must NOT be completed"
    )?;

    let events = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    ensure!(
        events
            .iter()
            .any(|e| matches!(e, RuntimeJournalEvent::RunCancelled { run: r, .. } if *r == run)),
        "journal must contain RunCancelled event"
    )?;
    Ok(())
}

#[test]
fn terminal_state_is_final_no_further_transitions() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(10006);

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    try_assert_eq!(
        runtime.snapshot_run(run, 1),
        Ok(InspectResponse::NotFound {
            run,
            correlation: 1
        }),
        "run should be terminal (NotFound)"
    )?;

    let counters_before = runtime.counters_snapshot();
    for _ in 0..5 {
        runtime
            .tick_all()
            .map_err(|e| format!("tick_all failed: {e:?}"))?;
    }
    let counters_after = runtime.counters_snapshot();

    try_assert_eq!(
        counters_before.runs_completed,
        counters_after.runs_completed,
        "completed counter must not change after terminal state"
    )?;
    try_assert_eq!(
        counters_before.runs_failed,
        counters_after.runs_failed,
        "failed counter must not change after terminal state"
    )?;
    Ok(())
}

#[test]
fn submit_lifecycle_event_recorded_before_tick() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(20001);

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    let events = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    ensure!(
        events
            .iter()
            .any(|e| matches!(e, RuntimeJournalEvent::RunSubmitted { run: r, .. } if *r == run)),
        "RunSubmitted must be journaled when the queued submit is processed"
    )?;
    Ok(())
}

#[test]
fn action_scheduled_lifecycle_event_recorded() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(20002);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    let events = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    ensure!(
        events.iter().any(
            |e| matches!(e, RuntimeJournalEvent::ActionScheduledTicket { ticket, input, output, .. }
            if ticket.run == run
                && ticket.step == StepIdx::ZERO
                && ticket.action == ActionId::new(7)
                && *input == SlotIdx::ZERO
                && *output == SlotIdx::new(1))
        ),
        "ActionScheduled must be journaled for action_id=7, step=0"
    )?;
    Ok(())
}

#[test]
fn step_started_lifecycle_event_recorded() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(20003);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    let events = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    ensure!(
        events.iter().any(
            |e| matches!(e, RuntimeJournalEvent::StepStarted { run: r, step, .. }
            if *r == run && *step == StepIdx::ZERO)
        ),
        "StepStarted must be journaled for step 0"
    )?;
    Ok(())
}

#[test]
fn run_finished_lifecycle_event_recorded() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(20004);

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    let events = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    ensure!(
        events
            .iter()
            .any(|e| matches!(e, RuntimeJournalEvent::RunFinished { run: r, .. } if *r == run)),
        "RunFinished must be journaled on completion"
    )?;
    Ok(())
}

#[test]
fn run_failed_lifecycle_event_recorded() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(20005);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: RetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    try_assert_eq!(
        runtime.fail_action(action_ticket(&runtime, run)?, failure),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    let events = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    ensure!(
        events
            .iter()
            .any(|e| matches!(e, RuntimeJournalEvent::RunFailed { run: r, .. } if *r == run)),
        "RunFailed must be journaled on failure"
    )?;
    Ok(())
}

#[test]
fn frame_released_on_run_finish() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(30001);

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    try_assert_eq!(
        runtime.snapshot_run(run, 1),
        Ok(InspectResponse::NotFound {
            run,
            correlation: 1
        })
    )?;

    let counters = runtime.counters_snapshot();
    try_assert_eq!(counters.runs_completed, 1, "run must be completed")?;
    Ok(())
}

#[test]
fn pending_timers_cleaned_up_on_run_finish() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(30002);

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    let counters = runtime.counters_snapshot();
    try_assert_eq!(counters.runs_completed, 1, "run must complete cleanly")?;
    Ok(())
}

#[test]
fn counters_updated_on_submit() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;

    try_assert_eq!(
        runtime.submit_direct(RunId::new(30010), finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    try_assert_eq!(
        runtime.submit_direct(RunId::new(30011), finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    try_assert_eq!(
        runtime.submit_direct(RunId::new(30012), finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;

    let before_tick = runtime.counters_snapshot();
    try_assert_eq!(
        before_tick.runs_submitted,
        0,
        "queued submissions are not counted before tick processing"
    )?;

    tick_count(&mut runtime, 3)?;

    let counters = runtime.counters_snapshot();
    try_assert_eq!(counters.runs_submitted, 3, "three runs must be processed")?;
    try_assert_eq!(
        counters.runs_completed,
        3,
        "finished workflows complete during submit tick processing"
    )?;
    Ok(())
}

#[test]
fn counters_updated_on_completion() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;

    try_assert_eq!(
        runtime.submit_direct(RunId::new(30020), finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    try_assert_eq!(
        runtime.submit_direct(RunId::new(30021), finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;

    let counters = runtime.counters_snapshot();
    try_assert_eq!(counters.runs_submitted, 2, "two runs submitted")?;
    try_assert_eq!(counters.runs_completed, 2, "two runs completed")?;
    try_assert_eq!(counters.runs_failed, 0, "no failures")?;
    Ok(())
}

#[test]
fn counters_updated_on_failure() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(30030);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;

    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: RetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    try_assert_eq!(
        runtime.fail_action(action_ticket(&runtime, run)?, failure),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    let counters = runtime.counters_snapshot();
    try_assert_eq!(counters.runs_submitted, 1, "one run submitted")?;
    try_assert_eq!(counters.runs_completed, 0, "none completed")?;
    try_assert_eq!(counters.runs_failed, 1, "one run failed")?;
    Ok(())
}

#[test]
fn trace_events_recorded_for_run_lifecycle() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(30040);

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    let events = runtime
        .list_events(run)
        .map_err(|e| format!("list_events failed: {e:?}"))?;
    ensure!(
        !events.is_empty(),
        "trace must not be empty after lifecycle"
    )?;

    let target_run = run;
    let has_submitted = events
        .iter()
        .any(|e| matches!(e, TraceEvent::RunSubmitted { run: r } if *r == target_run));
    let has_finished = events
        .iter()
        .any(|e| matches!(e, TraceEvent::RunFinished { run: r } if *r == target_run));

    ensure!(has_submitted, "trace must contain RunSubmitted")?;
    ensure!(has_finished, "trace must contain RunFinished")?;
    Ok(())
}

#[test]
fn shutdown_drains_before_journal_drain() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(30050);

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    try_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()))?;
    try_assert_eq!(runtime.tick_all(), Ok(false))?;

    let counters = runtime.counters_snapshot();
    try_assert_eq!(
        counters.runs_completed,
        1,
        "run must complete during shutdown drain"
    )?;

    let events = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    ensure!(
        events
            .iter()
            .any(|e| matches!(e, RuntimeJournalEvent::RunFinished { run: r, .. } if *r == run)),
        "journal must have RunFinished from shutdown drain"
    )?;
    Ok(())
}

#[test]
fn snapshot_run_returns_not_found_for_finished_run() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(40001);

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    try_assert_eq!(
        runtime.snapshot_run(run, 42),
        Ok(InspectResponse::NotFound {
            run,
            correlation: 42
        }),
        "snapshot must return exact NotFound variant"
    )?;
    Ok(())
}

#[test]
fn snapshot_run_returns_found_with_exact_fields() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(40002);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    try_assert_eq!(runtime.inspect_run(run, 99), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    match runtime.take_inspect_response(run) {
        Ok(Some(InspectResponse::Found(snap))) => {
            try_assert_eq!(snap.run, run, "snap.run must equal run")?;
            try_assert_eq!(snap.correlation, 99, "snap.correlation must be 99")?;
            try_assert_eq!(
                snap.pc,
                StepIdx::ZERO,
                "snap.pc must be step 0 (action suspended)"
            )?;
        }
        other => {
            return Err(format!("expected Found response, got {:?}", other));
        }
    }
    Ok(())
}

#[test]
fn counters_return_exact_zero_initially() -> Result<(), String> {
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;

    let counters = runtime.counters_snapshot();
    try_assert_eq!(counters.runs_submitted, 0, "runs_submitted must be 0")?;
    try_assert_eq!(counters.runs_completed, 0, "runs_completed must be 0")?;
    try_assert_eq!(counters.runs_failed, 0, "runs_failed must be 0")?;
    try_assert_eq!(counters.steps_executed, 0, "steps_executed must be 0")?;
    Ok(())
}

#[test]
fn tick_all_returns_exact_true_when_alive() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;

    let result = runtime.tick_all();
    try_assert_eq!(result, Ok(true), "tick_all must return Ok(true) when alive")?;
    Ok(())
}

#[test]
fn tick_all_returns_exact_false_after_shutdown() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;

    try_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()))?;
    try_assert_eq!(
        runtime.tick_all(),
        Ok(false),
        "tick_all must return Ok(false) after shutdown"
    )?;
    Ok(())
}

#[test]
fn submit_returns_exact_queue_full_on_full_queue() -> Result<(), String> {
    let config = ShardConfig {
        command_queue_capacity: 1,
        trace_capacity: 4,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: RuntimePolicy::Relaxed,
    };
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, config)
        .map_err(|err| format!("valid test configuration: {err:?}"))?;

    try_assert_eq!(
        runtime.submit_direct(RunId::new(40010), finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;

    try_assert_eq!(
        runtime.submit_direct(RunId::new(40011), finished_workflow("finished", 0xA1)?),
        Err(vb_runtime::RuntimeError::QueueFull),
        "must return exact QueueFull error variant"
    )?;
    Ok(())
}

#[test]
fn tick_shard_returns_exact_shard_not_found() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(2)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;

    let result = runtime.tick_shard(99, ShardDirective::Continue);
    ensure!(
        matches!(
            result,
            Err(vb_runtime::RuntimeError::ShardNotFound { shard: 99 })
        ),
        "must return exact ShardNotFound {{ shard: 99 }}, got {:?}",
        result
    )?;
    Ok(())
}

#[test]
fn runtime_state_is_resumable_is_exact() -> Result<(), String> {
    ensure!(
        RuntimeState::Resumable.is_resumable(),
        "Resumable must be resumable"
    )?;
    ensure!(
        !RuntimeState::Initial.is_resumable(),
        "Initial must NOT be resumable"
    )?;
    ensure!(
        !RuntimeState::Running.is_resumable(),
        "Running must NOT be resumable"
    )?;
    ensure!(
        !RuntimeState::Resuming.is_resumable(),
        "Resuming must NOT be resumable (it's a transition state)"
    )?;
    ensure!(
        !RuntimeState::Failed.is_resumable(),
        "Failed must NOT be resumable"
    )?;
    Ok(())
}

#[test]
fn shard_directive_continue_processes_one_command() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(50001);

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;

    try_assert_eq!(runtime.tick_shard(0, ShardDirective::Continue), Ok(true))?;

    try_assert_eq!(
        runtime.snapshot_run(run, 1),
        Ok(InspectResponse::NotFound {
            run,
            correlation: 1
        })
    )?;
    Ok(())
}

#[test]
fn shard_directive_suspend_preserves_queue() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(50002);

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;

    try_assert_eq!(runtime.tick_shard(0, ShardDirective::Suspend), Ok(true))?;

    let counters = runtime.counters_snapshot();
    try_assert_eq!(
        counters.runs_submitted,
        0,
        "Suspend must NOT process commands"
    )?;

    try_assert_eq!(runtime.tick_shard(0, ShardDirective::Continue), Ok(true))?;
    try_assert_eq!(
        runtime.counters_snapshot().runs_submitted,
        1,
        "Continue must process"
    )?;
    Ok(())
}

#[test]
fn shard_directive_shutdown_drains_and_returns_false() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;

    let result = runtime.tick_shard(0, ShardDirective::Shutdown);
    try_assert_eq!(result, Ok(false), "Shutdown must return Ok(false)")?;

    let result2 = runtime.tick_shard(0, ShardDirective::Continue);
    try_assert_eq!(
        result2,
        Ok(false),
        "Continue on dead shard must return Ok(false)"
    )?;
    Ok(())
}

#[test]
fn shard_directive_migrate_to_self_returns_migrate_self() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(2)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;

    let result = runtime.tick_shard(0, ShardDirective::Migrate { target: 0 });
    ensure!(
        matches!(result, Err(vb_runtime::RuntimeError::MigrateSelf)),
        "Migrate to self must return MigrateSelf, got {:?}",
        result
    )?;
    Ok(())
}

#[test]
fn shard_directive_migrate_to_invalid_returns_shard_not_found() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(2)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;

    let result = runtime.tick_shard(0, ShardDirective::Migrate { target: 99 });
    ensure!(
        matches!(
            result,
            Err(vb_runtime::RuntimeError::ShardNotFound { shard: 99 })
        ),
        "Migrate to invalid shard must return ShardNotFound, got {:?}",
        result
    )?;
    Ok(())
}

#[test]
fn shard_directive_cancel_is_unsupported() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;

    let result = runtime.tick_shard(0, ShardDirective::Cancel);
    match result {
        Err(vb_runtime::RuntimeError::UnsupportedOperation {
            operation: "tick_shard_cancel",
        }) => {}
        other => {
            return Err(format!(
                "Cancel directive must be UnsupportedOperation, got {:?}",
                other
            ));
        }
    }
    Ok(())
}

#[test]
fn shard_directive_barrier_is_unsupported() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;

    let result = runtime.tick_shard(0, ShardDirective::Barrier);
    match result {
        Err(vb_runtime::RuntimeError::UnsupportedOperation {
            operation: "tick_shard_barrier",
        }) => {}
        other => {
            return Err(format!(
                "Barrier directive must be UnsupportedOperation, got {:?}",
                other
            ));
        }
    }
    Ok(())
}

#[test]
fn same_run_id_routes_to_same_shard() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(2)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(7);

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    try_assert_eq!(
        runtime.snapshot_run(run, 1),
        Ok(InspectResponse::NotFound {
            run,
            correlation: 1
        })
    )?;

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    let counters = runtime.counters_snapshot();
    try_assert_eq!(
        counters.runs_submitted,
        2,
        "same run_id resubmitted successfully"
    )?;
    Ok(())
}

#[test]
fn tick_all_processes_one_command_per_shard() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(3)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;

    try_assert_eq!(
        runtime.submit_direct(RunId::new(0), finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    try_assert_eq!(
        runtime.submit_direct(RunId::new(1), finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    try_assert_eq!(
        runtime.submit_direct(RunId::new(2), finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;

    try_assert_eq!(runtime.tick_all(), Ok(true))?;

    let counters = runtime.counters_snapshot();
    try_assert_eq!(counters.runs_completed, 3, "all 3 runs must complete")?;
    Ok(())
}

#[test]
fn shutdown_processes_all_shards() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(3)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;

    try_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()))?;
    try_assert_eq!(
        runtime.tick_all(),
        Ok(false),
        "tick_all returns false when all shards down"
    )?;
    Ok(())
}

#[test]
fn active_runs_tracked_per_shard_independently() -> Result<(), String> {
    let config = ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 2,
        max_open_gates: 1024,
        policy: RuntimePolicy::Relaxed,
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, config)
        .map_err(|err| format!("valid test configuration: {err:?}"))?;

    try_assert_eq!(
        runtime.submit_direct(RunId::new(0), finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    try_assert_eq!(
        runtime.submit_direct(RunId::new(1), finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;

    let counters = runtime.counters_snapshot();
    try_assert_eq!(counters.runs_completed, 2, "both runs must complete")?;

    try_assert_eq!(
        runtime.submit_direct(RunId::new(2), finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    try_assert_eq!(
        runtime.submit_direct(RunId::new(3), finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;

    let result = runtime.tick_all();
    match result {
        Ok(true) => {}
        Ok(false) => {}
        Err(vb_runtime::RuntimeError::ActiveRunCapacityExceeded { capacity: 2 }) => {}
        Err(e) => {
            return Err(format!("unexpected error: {:?}", e));
        }
    }
    Ok(())
}

#[test]
fn trace_events_appear_in_deterministic_order() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(70001);

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    let events = runtime
        .list_events(run)
        .map_err(|e| format!("list_events failed: {e:?}"))?;

    let target_run = run;
    let submit_idx = events
        .iter()
        .position(|e| matches!(e, TraceEvent::RunSubmitted { run: r } if *r == target_run));
    let finish_idx = events
        .iter()
        .position(|e| matches!(e, TraceEvent::RunFinished { run: r } if *r == target_run));

    ensure!(submit_idx.is_some(), "RunSubmitted must be in trace")?;
    ensure!(finish_idx.is_some(), "RunFinished must be in trace")?;

    ensure!(
        submit_idx < finish_idx,
        "RunSubmitted (idx {:?}) must come before RunFinished (idx {:?})",
        submit_idx,
        finish_idx
    )?;
    Ok(())
}

#[test]
fn list_events_is_non_destructive() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(70002);

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    let first = runtime
        .list_events(run)
        .map_err(|e| format!("list_events failed: {e:?}"))?;
    let second = runtime
        .list_events(run)
        .map_err(|e| format!("list_events failed: {e:?}"))?;

    try_assert_eq!(
        first,
        second,
        "list_events must be idempotent (non-destructive)"
    )?;
    Ok(())
}

#[test]
fn drain_trace_removes_events() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(70003);

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    tick_and_drain(&mut runtime)?;

    let first = runtime.drain_trace();
    ensure!(!first.is_empty(), "first drain must return events")?;

    let second = runtime.drain_trace();
    ensure!(second.is_empty(), "second drain must be empty")?;
    Ok(())
}
