#![cfg(test)]
#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use std::sync::Arc;

use vb_core::action::{
    ActionFailure, ActionFailureCode, ActionOutputReady, Idempotency, RetryPolicy, RetrySafety,
    SideEffect,
};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::ids::{ActionId, RunId, SlotIdx};
use vb_core::value::{SlotValue, Taint};
use vb_core::workflow::CompiledWorkflow;
use vb_runtime::journal::{RuntimeJournalEvent, VolatileRuntimeJournal};
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::InspectResponse;

#[path = "common/mod.rs"]
mod common;

use common::runtime_fixture::{relaxed_config, shard_count, tick_and_drain, tick_count};
use common::workflow_fixture::{action_then_finish_workflow, finished_workflow};

fn required_capability(action: ActionId) -> Capability {
    Capability::new(Box::from("test.contract.required"), action)
}

fn test_action_name() -> Result<vb_core::action::ActionName, String> {
    vb_core::action::ActionName::new("test-action")
        .map_err(|err| format!("test fixture ActionName invalid: {err:?}"))
}

fn action_contract(
    action: ActionId,
    input_slots: u16,
    output_slots: u16,
    required: Option<Capability>,
) -> Result<vb_core::action::ActionContract, String> {
    let required_capabilities = match required {
        Some(cap) => Box::from([cap]),
        None => Box::from([]),
    };
    Ok(vb_core::action::ActionContract {
        id: action,
        name: test_action_name()?,
        input_slot_count: input_slots,
        output_slot_count: output_slots,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities,
    })
}

fn action_contracts_through(
    action: ActionId,
    input_slots: u16,
    output_slots: u16,
) -> Result<Box<[vb_core::action::ActionContract]>, String> {
    let target = action.get();
    let mut contracts = Vec::new();
    let mut id = 0u16;
    loop {
        let current = ActionId::new(id);
        if id == target {
            contracts.push(action_contract(
                current,
                input_slots,
                output_slots,
                Some(required_capability(current)),
            )?);
            break;
        }
        contracts.push(action_contract(current, 0, 0, None)?);
        id = id.saturating_add(1);
    }
    Ok(contracts.into_boxed_slice())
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
        action_contracts_through(action, 1, 1).map_err(|err| {
            vb_runtime::RuntimeError::ContractValidationError { action, error: err }
        })?,
    )
}

fn action_output(value: SlotValue) -> ActionOutputReady {
    ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value,
        taint: Taint::Clean,
        encoded_len: 8,
    }
}

#[test]
fn hp1_cancel_running_run_transitions_to_cancelled() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(20001);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;

    let counters_before = runtime.counters_snapshot();
    try_assert_eq!(
        counters_before.runs_completed,
        0,
        "run should be suspended waiting for action"
    )?;

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    let counters = runtime.counters_snapshot();
    try_assert_eq!(counters.runs_failed, 1, "cancelled run counts as failed")?;
    try_assert_eq!(counters.runs_completed, 0, "cancelled run is not completed")?;

    let events = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    ensure!(
        events.iter().any(|e| matches!(
            e,
            RuntimeJournalEvent::RunCancelled { run: r, .. } if *r == run
        )),
        "journal must contain RunCancelled event"
    )?;

    Ok(())
}

#[test]
fn hp3_cancel_action_suspended_run_removes_pending_action() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(20003);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;

    let ticket = runtime
        .lookup_pending_action_ticket(run, 0)
        .ok_or_else(|| "expected pending action ticket before cancel".to_string())?;

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    ensure!(
        runtime.lookup_pending_action_ticket(run, 0).is_none(),
        "pending action ticket must be None after cancel"
    )?;

    let journal_before = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;

    let failure = ActionFailure {
        code: ActionFailureCode::Rejected,
        retry_policy: RetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    try_assert_eq!(runtime.fail_action(ticket, failure), Ok(()))?;
    let tick_result = runtime.tick_all();
    try_assert_eq!(
        tick_result,
        Err(vb_runtime::RuntimeError::InvalidActionCompletion)
    )?;

    let journal_after = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    try_assert_eq!(
        journal_after,
        journal_before,
        "journal must be unchanged after stale action failure on cancelled run"
    )?;

    Ok(())
}

#[test]
fn hp4_action_after_cancel_returns_error() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(20004);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;

    let ticket = runtime
        .lookup_pending_action_ticket(run, 0)
        .ok_or_else(|| "expected pending action ticket before cancel".to_string())?;

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    ensure!(
        runtime.lookup_pending_action_ticket(run, 0).is_none(),
        "pending action ticket must be None after cancel"
    )?;

    let journal_before = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;

    try_assert_eq!(
        runtime.complete_action_with_output(ticket, action_output(SlotValue::I64(42))),
        Ok(())
    )?;
    let tick_result = runtime.tick_all();
    try_assert_eq!(tick_result, Err(vb_runtime::RuntimeError::RunNotFound))?;

    let journal_after = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    try_assert_eq!(
        journal_after,
        journal_before,
        "journal must be unchanged after stale action completion on cancelled run"
    )?;

    Ok(())
}

#[test]
fn ec1_terminal_cancelled_state_does_not_regress() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(20005);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    let counters_before = runtime.counters_snapshot();

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    let counters_after = runtime.counters_snapshot();
    try_assert_eq!(
        counters_before.runs_failed,
        counters_after.runs_failed,
        "failed counter should not change on second cancel"
    )?;
    try_assert_eq!(
        counters_before.runs_completed,
        counters_after.runs_completed,
        "completed counter should not change on second cancel"
    )?;

    Ok(())
}

#[test]
fn inv1_terminal_never_regresses_after_cancel() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(20006);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    let counters_before = runtime.counters_snapshot();

    for _ in 0..5 {
        runtime
            .tick_all()
            .map_err(|e| format!("tick_all failed: {e:?}"))?;
    }

    let counters_after = runtime.counters_snapshot();
    try_assert_eq!(
        counters_before.runs_failed,
        counters_after.runs_failed,
        "failed counter should not change after cancel"
    )?;
    try_assert_eq!(
        counters_before.runs_completed,
        counters_after.runs_completed,
        "completed counter should not change after cancel"
    )?;

    try_assert_eq!(
        runtime.snapshot_run(run, 1),
        Ok(InspectResponse::NotFound {
            run,
            correlation: 1
        }),
        "cancelled run should remain not found (terminal)"
    )?;

    Ok(())
}

#[test]
fn inv1_completed_run_terminal_never_regresses() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(20007);

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;

    let counters_before = runtime.counters_snapshot();
    try_assert_eq!(counters_before.runs_completed, 1, "run should be completed")?;

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    let counters_after = runtime.counters_snapshot();
    try_assert_eq!(
        counters_before.runs_completed,
        counters_after.runs_completed,
        "completed counter should not change after cancel on completed run"
    )?;

    Ok(())
}

#[test]
fn cancel_missing_run_returns_run_not_found_error() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(40001);

    let counters_before = runtime.counters_snapshot();
    let journal_before = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;

    let tick_result = runtime.tick_all();
    try_assert_eq!(tick_result, Err(vb_runtime::RuntimeError::RunNotFound))?;

    let counters_after = runtime.counters_snapshot();
    try_assert_eq!(
        counters_before.runs_failed,
        counters_after.runs_failed,
        "failed counter unchanged for missing run cancel"
    )?;

    let journal_after = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    try_assert_eq!(journal_after, journal_before, "journal unchanged")?;

    Ok(())
}

#[test]
fn cancel_terminal_run_produces_no_side_effects() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(40002);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    let counters_before = runtime.counters_snapshot();
    let journal_before = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    let counters_after = runtime.counters_snapshot();
    try_assert_eq!(
        counters_before.runs_failed,
        counters_after.runs_failed,
        "failed counter unchanged on second cancel"
    )?;

    let journal_after = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    let cancelled_count = journal_after
        .iter()
        .filter(|e| matches!(e, RuntimeJournalEvent::RunCancelled { run: r, .. } if *r == run))
        .count();
    try_assert_eq!(cancelled_count, 1, "exactly one RunCancelled event")?;
    try_assert_eq!(journal_after, journal_before, "journal unchanged")?;

    Ok(())
}

#[test]
fn second_cancel_after_first_cancel_retains_one_event() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(50007);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    let events_after_first = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    let cancel_count_first = events_after_first
        .iter()
        .filter(|e| matches!(e, RuntimeJournalEvent::RunCancelled { run: r, .. } if *r == run))
        .count();
    try_assert_eq!(cancel_count_first, 1)?;

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    let events_after_second = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    let cancel_count_second = events_after_second
        .iter()
        .filter(|e| matches!(e, RuntimeJournalEvent::RunCancelled { run: r, .. } if *r == run))
        .count();
    try_assert_eq!(
        cancel_count_second,
        1,
        "still exactly one RunCancelled event"
    )?;

    Ok(())
}

#[test]
fn action_completion_after_cancel_returns_error() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(60001);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;

    let ticket = runtime
        .lookup_pending_action_ticket(run, 0)
        .ok_or_else(|| "expected pending action ticket before cancel".to_string())?;

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    ensure!(
        runtime.lookup_pending_action_ticket(run, 0).is_none(),
        "pending action ticket must be None after cancel"
    )?;

    let journal_before = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;

    try_assert_eq!(
        runtime.complete_action_with_output(ticket, action_output(SlotValue::I64(42)),),
        Ok(())
    )?;

    let tick_result = runtime.tick_all();
    try_assert_eq!(tick_result, Err(vb_runtime::RuntimeError::RunNotFound))?;

    let journal_after = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    try_assert_eq!(
        journal_after,
        journal_before,
        "journal must be unchanged after stale action completion on cancelled run"
    )?;

    Ok(())
}

#[test]
fn action_failure_after_cancel_returns_error() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(60002);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;

    let ticket = runtime
        .lookup_pending_action_ticket(run, 0)
        .ok_or_else(|| "expected pending action ticket before cancel".to_string())?;

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    ensure!(
        runtime.lookup_pending_action_ticket(run, 0).is_none(),
        "pending action ticket must be None after cancel"
    )?;

    let journal_before = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;

    let failure = ActionFailure {
        code: ActionFailureCode::Rejected,
        retry_policy: RetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    try_assert_eq!(runtime.fail_action(ticket, failure), Ok(()))?;

    let tick_result = runtime.tick_all();
    try_assert_eq!(
        tick_result,
        Err(vb_runtime::RuntimeError::InvalidActionCompletion)
    )?;

    let journal_after = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    try_assert_eq!(
        journal_after,
        journal_before,
        "journal must be unchanged after stale action failure on cancelled run"
    )?;

    Ok(())
}

#[test]
fn stale_action_after_cancel_does_not_mutate_state() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(60005);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;

    let ticket = runtime
        .lookup_pending_action_ticket(run, 0)
        .ok_or_else(|| "expected pending action ticket before cancel".to_string())?;

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    ensure!(
        runtime.lookup_pending_action_ticket(run, 0).is_none(),
        "pending action ticket must be None after cancel"
    )?;

    let counters_before = runtime.counters_snapshot();
    let journal_before = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;

    try_assert_eq!(
        runtime.complete_action_with_output(ticket, action_output(SlotValue::I64(99)),),
        Ok(())
    )?;
    let tick_result = runtime.tick_all();
    try_assert_eq!(tick_result, Err(vb_runtime::RuntimeError::RunNotFound))?;

    let counters_after = runtime.counters_snapshot();
    try_assert_eq!(
        counters_before.runs_failed,
        counters_after.runs_failed,
        "failed counter unchanged after stale action"
    )?;
    try_assert_eq!(
        counters_before.runs_completed,
        counters_after.runs_completed,
        "completed counter unchanged after stale action"
    )?;

    let journal_after = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    try_assert_eq!(
        journal_after,
        journal_before,
        "journal unchanged after stale action attempt"
    )?;

    Ok(())
}

#[test]
fn kill_live_run_produces_runkilled_journal_event() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(70001);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;

    let counters_before = runtime.counters_snapshot();
    try_assert_eq!(counters_before.runs_completed, 0)?;

    try_assert_eq!(runtime.kill_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    let counters = runtime.counters_snapshot();
    try_assert_eq!(counters.runs_failed, 1, "killed run counts as failed")?;

    let events = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    ensure!(
        events.iter().any(|e| matches!(
            e,
            RuntimeJournalEvent::RunKilled { run: r, .. } if *r == run
        )),
        "journal must contain RunKilled event after kill"
    )?;

    Ok(())
}

#[test]
fn kill_missing_run_returns_run_not_found_error() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(70002);

    let counters_before = runtime.counters_snapshot();

    try_assert_eq!(runtime.kill_run(run), Ok(()))?;

    let tick_result = runtime.tick_all();
    try_assert_eq!(tick_result, Err(vb_runtime::RuntimeError::RunNotFound))?;

    let counters_after = runtime.counters_snapshot();
    try_assert_eq!(
        counters_before.runs_failed,
        counters_after.runs_failed,
        "failed counter unchanged for missing run kill"
    )?;

    Ok(())
}

#[test]
fn kill_on_cancelled_run_is_idempotent() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(70003);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    let counters_before = runtime.counters_snapshot();

    try_assert_eq!(runtime.kill_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    let counters_after = runtime.counters_snapshot();
    try_assert_eq!(
        counters_before.runs_failed,
        counters_after.runs_failed,
        "failed counter unchanged after kill on cancelled run"
    )?;

    let events = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    let killed_count = events
        .iter()
        .filter(|e| matches!(e, RuntimeJournalEvent::RunKilled { run: r, .. } if *r == run))
        .count();
    try_assert_eq!(
        killed_count,
        0,
        "no RunKilled event for already-cancelled run"
    )?;

    Ok(())
}

#[test]
fn second_kill_after_first_kill_produces_no_extra_event() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(70004);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;

    try_assert_eq!(runtime.kill_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    let counters_before = runtime.counters_snapshot();

    try_assert_eq!(runtime.kill_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    let counters_after = runtime.counters_snapshot();
    try_assert_eq!(
        counters_before.runs_failed,
        counters_after.runs_failed,
        "failed counter unchanged on second kill"
    )?;

    let events = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    let killed_count = events
        .iter()
        .filter(|e| matches!(e, RuntimeJournalEvent::RunKilled { run: r, .. } if *r == run))
        .count();
    try_assert_eq!(
        killed_count,
        1,
        "exactly one RunKilled event after double kill"
    )?;

    Ok(())
}

#[test]
fn action_completion_after_kill_returns_error() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(70005);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;

    let ticket = runtime
        .lookup_pending_action_ticket(run, 0)
        .ok_or_else(|| "expected pending action ticket before kill".to_string())?;

    try_assert_eq!(runtime.kill_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    ensure!(
        runtime.lookup_pending_action_ticket(run, 0).is_none(),
        "pending action ticket must be None after kill"
    )?;

    let journal_before = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;

    try_assert_eq!(
        runtime.complete_action_with_output(ticket, action_output(SlotValue::I64(42)),),
        Ok(())
    )?;

    let tick_result = runtime.tick_all();
    try_assert_eq!(tick_result, Err(vb_runtime::RuntimeError::RunNotFound))?;

    let journal_after = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    try_assert_eq!(
        journal_after,
        journal_before,
        "journal must be unchanged after stale action completion on killed run"
    )?;

    Ok(())
}

#[test]
fn cancel_after_kill_is_idempotent() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(70006);

    try_assert_eq!(
        submit_action_then_finish(
            &runtime,
            run,
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;

    try_assert_eq!(runtime.kill_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    let counters_before = runtime.counters_snapshot();

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    let counters_after = runtime.counters_snapshot();
    try_assert_eq!(
        counters_before.runs_failed,
        counters_after.runs_failed,
        "failed counter unchanged after cancel-on-killed"
    )?;

    let events = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    let cancelled_count = events
        .iter()
        .filter(|e| matches!(e, RuntimeJournalEvent::RunCancelled { run: r, .. } if *r == run))
        .count();
    try_assert_eq!(cancelled_count, 0, "no RunCancelled after cancel-on-killed")?;

    Ok(())
}

#[test]
fn kill_on_a_completed_run_changes_nothing() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(70007);
    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("finished", 0xA1)?),
        Ok(())
    )?;
    tick_count(&mut runtime, 2)?;
    let snapshot = || {
        journal
            .snapshot()
            .map_err(|e| format!("journal snapshot failed: {e:?}"))
    };
    let events = snapshot()?;
    let counters = runtime.counters_snapshot();
    try_assert_eq!(counters.runs_completed, 1)?;

    try_assert_eq!(runtime.kill_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;

    try_assert_eq!(snapshot()?, events)?;
    let after = runtime.counters_snapshot();
    try_assert_eq!(after.runs_completed, 1)?;
    try_assert_eq!(after.runs_failed, counters.runs_failed)?;
    Ok(())
}

#[test]
fn action_failure_after_kill_returns_error() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(70008);
    let workflow = action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?;
    try_assert_eq!(submit_action_then_finish(&runtime, run, workflow), Ok(()))?;
    tick_count(&mut runtime, 2)?;
    let ticket = runtime
        .lookup_pending_action_ticket(run, 0)
        .ok_or("expected pending action ticket before kill")?;

    try_assert_eq!(runtime.kill_run(run), Ok(()))?;
    tick_and_drain(&mut runtime)?;
    let killed = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;

    let failure = ActionFailure {
        code: ActionFailureCode::Rejected,
        retry_policy: RetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    try_assert_eq!(runtime.fail_action(ticket, failure), Ok(()))?;
    try_assert_eq!(
        runtime.tick_all(),
        Err(vb_runtime::RuntimeError::InvalidActionCompletion)
    )?;
    let after = journal
        .snapshot()
        .map_err(|e| format!("journal snapshot failed: {e:?}"))?;
    try_assert_eq!(after, killed, "a stale failure must not be journaled")?;
    Ok(())
}
