#[test]
fn action_failure_without_handler_emits_action_failed_before_run_failed()
-> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let wf = require_workflow("suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(600);
    submit_run(&mut shard, run, wf, &[(SlotIdx::ZERO, SlotValue::I64(0))]);
    let ticket = make_ticket(run, StepIdx::ZERO, 1);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket,
            failure: non_retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let events = require_snapshot(&journal).map_err(proptest::test_runner::TestCaseError::fail)?;
    assert_event_order(
        &events,
        RuntimeJournalEvent::ActionFailed {
            run,
            step: StepIdx::ZERO,
            action: ActionId::new(0),
            attempt: 1,
        },
        RuntimeJournalEvent::RunFailed { run, attempt: 1 },
    );
    Ok(())
}

#[test]
fn action_failure_routes_to_error_handler() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let wf = require_workflow("error_handler", error_handler_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(61);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let ticket = pending_ticket(&shard, run, StepIdx::new(1), 1)?;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket,
            failure: non_retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 0);
    Ok(())
}

#[test]
fn action_failure_routed_to_handler_emits_action_failed_before_handler_step()
-> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let wf = require_workflow("error_handler", error_handler_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(610);
    submit_run(&mut shard, run, wf, &[(SlotIdx::ZERO, SlotValue::I64(0))]);
    let ticket = pending_ticket(&shard, run, StepIdx::new(1), 1)?;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket,
            failure: non_retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let events = require_snapshot(&journal).map_err(proptest::test_runner::TestCaseError::fail)?;
    assert_event_order(
        &events,
        RuntimeJournalEvent::ActionFailed {
            run,
            step: StepIdx::new(1),
            action: ActionId::new(0),
            attempt: 1,
        },
        RuntimeJournalEvent::StepStarted {
            run,
            step: StepIdx::new(2),
            attempt: 1,
        },
    );
    Ok(())
}

#[test]
fn action_failure_unknown_run_returns_run_not_found() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let ticket = make_ticket(RunId::new(9999), StepIdx::ZERO, 1);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket,
            failure: non_retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    Ok(())
}

#[test]
fn retry_exhaustion_emits_single_action_failed() -> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let run = RunId::new(620);
    submit_run(
        &mut shard,
        run,
        retry_workflow().map_err(proptest::test_runner::TestCaseError::fail)?,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    enqueue_action_failure(&mut shard, run, StepIdx::new(1), 1)?;
    enqueue_action_failure(&mut shard, run, StepIdx::new(1), 2)?;
    let events = require_snapshot(&journal).map_err(proptest::test_runner::TestCaseError::fail)?;
    assert_retry_exhaustion_journal(&events, run);
    Ok(())
}

#[test]
fn ask_answer_completes_ask_workflow() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = ask_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(70);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithContracts {
            run,
            workflow: wf,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 1);
    let ticket = shard
        .lookup_pending_ask_ticket(run, StepIdx::new(2))
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("active ask boundary must issue a ticket")
        })?;
    let answer = AskAnswer {
        ticket,
        answer_slot: SlotIdx::new(2),
        value: SlotValue::I64(77),
        taint: Taint::Clean,
        encoded_len: 0,
    };
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::AskAnswered { answer }), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    Ok(())
}

#[test]
fn stale_ask_ticket_is_rejected_after_same_step_is_scheduled_again()
-> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let wf = require_workflow("ask", ask_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(71);
    submit_run(&mut shard, run, wf, &[]);
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let first = shard
        .lookup_pending_ask_ticket(run, StepIdx::new(2))
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("first ask boundary must issue a ticket")
        })?;
    let state = shard.take_run_state(run).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!(
            "suspended ask state must be checked out: {error:?}"
        ))
    })?;
    let _previous_timer = shard.pending_timer_remove(run);
    proptest::prop_assert!(
        matches!(
            shard
                .await_timer(run, state, PendingTimerKind::Ask)
                .map_err(|error| proptest::test_runner::TestCaseError::fail(format!(
                    "ask reschedule failed: {error:?}"
                )))?,
            crate::shard::transitions::TransitionOutcome::Applied
        ),
        "assertion failed: {}",
        stringify!(matches!(
            shard
                .await_timer(run, state, PendingTimerKind::Ask)
                .map_err(|error| proptest::test_runner::TestCaseError::fail(format!(
                    "ask reschedule failed: {error:?}"
                )))?,
            crate::shard::transitions::TransitionOutcome::Applied
        ))
    );
    let second = shard
        .lookup_pending_ask_ticket(run, StepIdx::new(2))
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("reentered ask boundary must issue a ticket")
        })?;
    if first == second {
        return Err(proptest::test_runner::TestCaseError::fail(String::from(
            "reentered ask ticket reused its durable sequence",
        )));
    }

    let before = journal.snapshot().map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("journal snapshot failed: {error:?}"))
    })?;
    let stale_answer = AskAnswer::new(first, SlotIdx::new(2), SlotValue::I64(88), Taint::Clean);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::AskAnswered {
            answer: stale_answer
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidActionCompletion));
    proptest::prop_assert_eq!(
        journal
            .snapshot()
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!(
                "journal snapshot failed: {error:?}"
            )))?,
        before
    );
    Ok(())
}

#[test]
fn ask_answer_unknown_run_returns_run_not_found() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let answer = AskAnswer {
        ticket: AskTicket {
            run: RunId::new(9999),
            ask_step: StepIdx::ZERO,
            resume_step: StepIdx::new(1),

            answer_slot: vb_core::ids::SlotIdx::ZERO,
            boundary_seq: vb_storage::EventSeq::ZERO,
        },
        answer_slot: SlotIdx::ZERO,
        value: SlotValue::I64(0),
        taint: Taint::Clean,
        encoded_len: 0,
    };
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::AskAnswered { answer }), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    Ok(())
}

#[test]
fn timer_fire_advances_wait_to_completion() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let wf = require_workflow("wait_workflow", wait_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(80);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithContracts {
            run,
            workflow: wf,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 1);
    proptest::prop_assert_eq!(shard.enqueue(timer_command(&shard, run)?), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    Ok(())
}

#[test]
fn timer_fire_for_non_timer_run_returns_invalid_timer_fire() -> proptest::test_runner::TestCaseResult
{
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(81);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            inputs: Box::from([(vb_core::SlotIdx::ZERO, vb_core::SlotValue::I64(0))]),
            run,
            workflow: wf,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.enqueue(invalid_timer_command(run)), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidTimerFire));
    Ok(())
}

#[test]
fn timer_fire_unknown_run_returns_run_not_found() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    proptest::prop_assert_eq!(
        shard.enqueue(invalid_timer_command(RunId::new(9999))),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidTimerFire));
    Ok(())
}

#[test]
fn cancel_removes_active_run_and_increments_failed() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(90);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel { run, reason: None }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    Ok(())
}

#[test]
fn cancel_nonexistent_run_succeeds_without_counter_change() -> proptest::test_runner::TestCaseResult
{
    let mut shard = Shard::new(small_config())?;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel {
            run: RunId::new(9999),
            reason: None
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 0);
    Ok(())
}

#[test]
fn finish_run_appends_run_finished_event_and_inserts_terminal_run()
-> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let Some(wf) = finished_workflow() else {
        return Ok(());
    };
    let run = RunId::new(500);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithContracts {
            run,
            workflow: wf,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    proptest::prop_assert!(shard.terminal_runs_contains(run));
    let events = require_snapshot(&journal).map_err(proptest::test_runner::TestCaseError::fail)?;
    let has_run_finished = events
        .iter()
        .any(|e| matches!(e, RuntimeJournalEvent::RunFinished { run: r, .. } if *r == run));
    proptest::prop_assert!(
        has_run_finished,
        "RunFinished event not found in journal: {events:?}"
    );
    Ok(())
}

#[test]
fn retry_remaining_advances_attempt_and_resumes_drive() -> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let run = RunId::new(501);
    submit_run(
        &mut shard,
        run,
        retry_workflow().map_err(proptest::test_runner::TestCaseError::fail)?,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    let state = shard
        .run_state_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run should exist"))?;
    proptest::prop_assert_eq!(state.action_attempts.get(1).copied(), Some(1));
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: pending_ticket(&shard, run, StepIdx::new(1), 1)?,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let state = shard.run_state_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("run should exist after retry")
    })?;
    proptest::prop_assert_eq!(state.action_attempts.get(1).copied(), Some(2));
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    Ok(())
}

#[test]
fn retry_exhausted_fails_run_when_no_more_attempts() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let run = RunId::new(502);
    submit_run(
        &mut shard,
        run,
        retry_workflow().map_err(proptest::test_runner::TestCaseError::fail)?,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: pending_ticket(&shard, run, StepIdx::new(1), 1)?,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: pending_ticket(&shard, run, StepIdx::new(1), 2)?,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    Ok(())
}

#[test]
fn non_retryable_failure_fails_run_immediately() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let run = RunId::new(503);
    submit_run(
        &mut shard,
        run,
        retry_workflow().map_err(proptest::test_runner::TestCaseError::fail)?,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: pending_ticket(&shard, run, StepIdx::new(1), 1)?,
            failure: non_retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    Ok(())
}

#[test]
fn action_failure_drives_error_handler_when_no_retry_metadata()
-> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let wf = require_workflow("error_handler", error_handler_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(504);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: pending_ticket(&shard, run, StepIdx::new(1), 1)?,
            failure: non_retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    Ok(())
}

#[test]
fn handle_action_failure_rejects_when_step_out_of_bounds() -> proptest::test_runner::TestCaseResult
{
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(505);
    submit_run(&mut shard, run, wf, &[(SlotIdx::ZERO, SlotValue::I64(0))]);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: make_ticket(run, StepIdx::new(99), 1),
            failure: non_retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidActionCompletion));
    Ok(())
}

use crate::admission::RunAdmission;
use crate::engine::types::{EvidenceCollector, RuntimeEngineError, RuntimeSignal};
use vb_core::budget::AggregateResourceBudget;
use vb_core::engine::EngineError;

fn total_slots_written_budget(max_total_slots_written: u32) -> AggregateResourceBudget {
    AggregateResourceBudget {
        max_steps_executable: 100,
        max_action_tickets: 10,
        max_parallel_in_flight: 10,
        max_retries_per_action: 10,
        max_gather_pages: 10,
        max_gather_items: 10,
        max_for_each_iterations: 10,
        max_together_branches: 10,
        max_repeat_attempts: 10,
        max_run_time_seconds: 100,
        max_result_bytes: 100,
        max_total_slots_written,
        max_timer_entries: 100,
        max_trace_events: 100,
        max_queue_depth: 100,
        max_journal_batch_bytes: 100,
        max_ipc_payload_bytes: 100,
        max_blob_bytes: 100,
        max_input_bytes: 100,
        max_step_budget_per_tick: 100,
        max_transitions_per_tick: 100,
        max_open_gates: 10,
        max_signal_subscriptions: 10,
        max_incident_emissions: 100,
        max_transitions: 100,
        max_journal_bytes_total: 100,
        max_value_store_entries: 100,
        max_cost_units: 100,
    }
}

fn two_slot_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let first = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let second = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(2)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(1),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("two_slot_budget"),
        digest: WorkflowDigest::from_bytes([11; 32]),
        nodes: Box::from([first, second, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(10)]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

fn rewrite_slot_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let first = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let second = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(2)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("rewrite_slot_budget"),
        digest: WorkflowDigest::from_bytes([12; 32]),
        nodes: Box::from([first, second, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(10)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

#[test]
fn drive_state_fails_when_written_slots_exceed_admitted_limit()
-> proptest::test_runner::TestCaseResult {
    let workflow = two_slot_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("two slot workflow builds"))?;
    let run = RunId::new(740);
    let digest = workflow.digest();
    let mut state = crate::shard::helpers::make_run_state(workflow, run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run state builds"))?;
    state.admission = Some(RunAdmission::with_budget(
        digest,
        run,
        CapabilitySet::empty(),
        vb_core::policy::RuntimePolicy::Relaxed,
        total_slots_written_budget(1),
    ));
    let mut evidence = EvidenceCollector::new();
    let result = Shard::drive_state_with_manual_gates(&mut state, 100, 0, &mut evidence);
    proptest::prop_assert!(
        matches!(
            result,
            Err(RuntimeEngineError::Core(EngineError::BudgetExceeded {
                budget: "total_slots_written",
                limit: 1,
            }))
        ),
        "assertion failed: {}",
        stringify!(matches!(
            result,
            Err(RuntimeEngineError::Core(EngineError::BudgetExceeded {
                budget: "total_slots_written",
                limit: 1,
            }))
        ))
    );
    Ok(())
}

#[test]
fn drive_state_at_written_slots_limit_finishes() -> proptest::test_runner::TestCaseResult {
    let workflow = two_slot_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("two slot workflow builds"))?;
    let run = RunId::new(741);
    let digest = workflow.digest();
    let mut state = crate::shard::helpers::make_run_state(workflow, run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run state builds"))?;
    state.admission = Some(RunAdmission::with_budget(
        digest,
        run,
        CapabilitySet::empty(),
        vb_core::policy::RuntimePolicy::Relaxed,
        total_slots_written_budget(2),
    ));
    let mut evidence = EvidenceCollector::new();
    let result = Shard::drive_state_with_manual_gates(&mut state, 100, 0, &mut evidence);
    proptest::prop_assert!(matches!(result, Ok(RuntimeSignal::Finished(_))));
    Ok(())
}

#[test]
fn drive_state_rewriting_one_slot_stays_within_limit() -> proptest::test_runner::TestCaseResult {
    let workflow = rewrite_slot_workflow().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("rewrite slot workflow builds")
    })?;
    let run = RunId::new(742);
    let digest = workflow.digest();
    let mut state = crate::shard::helpers::make_run_state(workflow, run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run state builds"))?;
    state.admission = Some(RunAdmission::with_budget(
        digest,
        run,
        CapabilitySet::empty(),
        vb_core::policy::RuntimePolicy::Relaxed,
        total_slots_written_budget(1),
    ));
    let mut evidence = EvidenceCollector::new();
    let result = Shard::drive_state_with_manual_gates(&mut state, 100, 0, &mut evidence);
    proptest::prop_assert!(matches!(result, Ok(RuntimeSignal::Finished(_))));
    Ok(())
}

#[test]
fn drive_state_without_admitted_budget_ignores_written_slots()
-> proptest::test_runner::TestCaseResult {
    let workflow = two_slot_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("two slot workflow builds"))?;
    let run = RunId::new(743);
    let mut state = crate::shard::helpers::make_run_state(workflow, run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run state builds"))?;
    let mut evidence = EvidenceCollector::new();
    let result = Shard::drive_state_with_manual_gates(&mut state, 100, 0, &mut evidence);
    proptest::prop_assert!(matches!(result, Ok(RuntimeSignal::Finished(_))));
    Ok(())
}

fn steps_executable_budget(max_steps_executable: u32) -> AggregateResourceBudget {
    AggregateResourceBudget {
        max_steps_executable,
        max_action_tickets: 10,
        max_parallel_in_flight: 10,
        max_retries_per_action: 10,
        max_gather_pages: 10,
        max_gather_items: 10,
        max_for_each_iterations: 10,
        max_together_branches: 10,
        max_repeat_attempts: 10,
        max_run_time_seconds: 100,
        max_result_bytes: 100,
        max_total_slots_written: 100,
        max_timer_entries: 100,
        max_trace_events: 100,
        max_queue_depth: 100,
        max_journal_batch_bytes: 100,
        max_ipc_payload_bytes: 100,
        max_blob_bytes: 100,
        max_input_bytes: 100,
        max_step_budget_per_tick: 100,
        max_transitions_per_tick: 100,
        max_open_gates: 10,
        max_signal_subscriptions: 10,
        max_incident_emissions: 100,
        max_transitions: 100,
        max_journal_bytes_total: 100,
        max_value_store_entries: 100,
        max_cost_units: 100,
    }
}

fn drive_state_with_steps_budget(
    run: RunId,
    max_steps_executable: u32,
    prior_executions: u64,
) -> Result<Result<RuntimeSignal, RuntimeEngineError>, proptest::test_runner::TestCaseError> {
    let workflow = two_slot_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("two slot workflow builds"))?;
    let digest = workflow.digest();
    let mut state = crate::shard::helpers::make_run_state(workflow, run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run state builds"))?;
    state.admission = Some(RunAdmission::with_budget(
        digest,
        run,
        CapabilitySet::empty(),
        vb_core::policy::RuntimePolicy::Relaxed,
        steps_executable_budget(max_steps_executable),
    ));
    for _ in 0..prior_executions {
        state.frame.increment_executed()?;
    }
    let mut evidence = EvidenceCollector::new();
    Ok(Shard::drive_state_with_manual_gates(
        &mut state,
        100,
        0,
        &mut evidence,
    ))
}

#[test]
fn drive_state_fails_when_executed_steps_exceed_admitted_limit()
-> proptest::test_runner::TestCaseResult {
    let result = drive_state_with_steps_budget(RunId::new(754), 2, 0)?;
    proptest::prop_assert!(
        matches!(
            result,
            Err(RuntimeEngineError::Core(EngineError::BudgetExceeded {
                budget: "steps_executable",
                limit: 2,
            }))
        ),
        "unexpected drive result: {result:?}"
    );
    Ok(())
}

#[test]
fn drive_state_at_steps_executable_limit_finishes() -> proptest::test_runner::TestCaseResult {
    let result = drive_state_with_steps_budget(RunId::new(755), 3, 0)?;
    proptest::prop_assert!(
        matches!(result, Ok(RuntimeSignal::Finished(_))),
        "unexpected drive result: {result:?}"
    );
    Ok(())
}

#[test]
fn drive_state_counts_prior_executions_against_steps_executable_limit()
-> proptest::test_runner::TestCaseResult {
    let result = drive_state_with_steps_budget(RunId::new(756), 5, 3)?;
    proptest::prop_assert!(
        matches!(
            result,
            Err(RuntimeEngineError::Core(EngineError::BudgetExceeded {
                budget: "steps_executable",
                limit: 5,
            }))
        ),
        "unexpected drive result: {result:?}"
    );
    Ok(())
}

#[test]
fn drive_state_retried_run_within_steps_executable_limit_finishes()
-> proptest::test_runner::TestCaseResult {
    let result = drive_state_with_steps_budget(RunId::new(757), 5, 2)?;
    proptest::prop_assert!(
        matches!(result, Ok(RuntimeSignal::Finished(_))),
        "unexpected drive result: {result:?}"
    );
    Ok(())
}

#[test]
fn drive_state_without_admitted_budget_ignores_steps_executable()
-> proptest::test_runner::TestCaseResult {
    let workflow = two_slot_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("two slot workflow builds"))?;
    let run = RunId::new(758);
    let mut state = crate::shard::helpers::make_run_state(workflow, run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run state builds"))?;
    let mut evidence = EvidenceCollector::new();
    let result = Shard::drive_state_with_manual_gates(&mut state, 100, 0, &mut evidence);
    proptest::prop_assert!(matches!(result, Ok(RuntimeSignal::Finished(_))));
    Ok(())
}
fn parallel_in_flight_budget(max_parallel_in_flight: u16) -> AggregateResourceBudget {
    AggregateResourceBudget {
        max_steps_executable: 100,
        max_action_tickets: 10,
        max_parallel_in_flight,
        max_retries_per_action: 10,
        max_gather_pages: 10,
        max_gather_items: 10,
        max_for_each_iterations: 10,
        max_together_branches: 10,
        max_repeat_attempts: 10,
        max_run_time_seconds: 100,
        max_result_bytes: 100,
        max_total_slots_written: 100,
        max_timer_entries: 100,
        max_trace_events: 100,
        max_queue_depth: 100,
        max_journal_batch_bytes: 100,
        max_ipc_payload_bytes: 100,
        max_blob_bytes: 100,
        max_input_bytes: 100,
        max_step_budget_per_tick: 100,
        max_transitions_per_tick: 100,
        max_open_gates: 10,
        max_signal_subscriptions: 10,
        max_incident_emissions: 100,
        max_transitions: 100,
        max_journal_bytes_total: 100,
        max_value_store_entries: 100,
        max_cost_units: 100,
    }
}

fn parallel_together_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_deadline = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let together = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::TogetherStart {
            branches: Box::from([StepIdx::new(2), StepIdx::new(4)]),
            join: StepIdx::new(6),
        },
        Some(SlotIdx::new(1)),
        None,
    );
    let branch_one = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::TogetherBranch {
            branch: 0.into(),
            entry: StepIdx::new(3),
            join: StepIdx::new(6),
            accumulator: SlotIdx::new(1),
        },
        Some(SlotIdx::ZERO),
        None,
    );
    let wait = vb_core::workflow::node(
        StepIdx::new(3),
        CompiledNodeKind::WaitUntil {
            deadline_slot: SlotIdx::ZERO,
        },
        None,
        Some(StepIdx::new(4)),
    );
    let branch_two = vb_core::workflow::node(
        StepIdx::new(4),
        CompiledNodeKind::TogetherBranch {
            branch: 1.into(),
            entry: StepIdx::new(5),
            join: StepIdx::new(6),
            accumulator: SlotIdx::new(1),
        },
        Some(SlotIdx::ZERO),
        None,
    );
    let set_branch_result = vb_core::workflow::node(
        StepIdx::new(5),
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(6)),
    );
    let join = vb_core::workflow::node(
        StepIdx::new(6),
        CompiledNodeKind::TogetherJoin {
            branch_count: 2.into(),
            accumulator: SlotIdx::new(1),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(7)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(7),
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("parallel_in_flight_budget"),
        digest: WorkflowDigest::from_bytes([7; 32]),
        nodes: Box::from([
            set_deadline,
            together,
            branch_one,
            wait,
            branch_two,
            set_branch_result,
            join,
            finish,
        ]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(10)]),
        slot_count: 3,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

#[test]
fn drive_state_fails_when_parallel_in_flight_exceeds_admitted_limit()
-> proptest::test_runner::TestCaseResult {
    let workflow = parallel_together_workflow().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("parallel together workflow builds")
    })?;
    let run = RunId::new(730);
    let digest = workflow.digest();
    let mut state = crate::shard::helpers::make_run_state(workflow, run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run state builds"))?;
    state.admission = Some(RunAdmission::with_budget(
        digest,
        run,
        CapabilitySet::empty(),
        vb_core::policy::RuntimePolicy::Relaxed,
        parallel_in_flight_budget(1),
    ));
    let mut evidence = EvidenceCollector::new();
    let result = Shard::drive_state_with_manual_gates(&mut state, 100, 0, &mut evidence);
    proptest::prop_assert!(
        matches!(
            result,
            Err(RuntimeEngineError::Core(EngineError::BudgetExceeded {
                budget: "parallel_in_flight",
                limit: 1,
            }))
        ),
        "assertion failed: {}",
        stringify!(matches!(
            result,
            Err(RuntimeEngineError::Core(EngineError::BudgetExceeded {
                budget: "parallel_in_flight",
                limit: 1,
            }))
        ))
    );
    Ok(())
}

#[test]
fn drive_state_at_parallel_in_flight_limit_suspends_on_wait()
-> proptest::test_runner::TestCaseResult {
    let workflow = parallel_together_workflow().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("parallel together workflow builds")
    })?;
    let run = RunId::new(731);
    let digest = workflow.digest();
    let mut state = crate::shard::helpers::make_run_state(workflow, run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run state builds"))?;
    state.admission = Some(RunAdmission::with_budget(
        digest,
        run,
        CapabilitySet::empty(),
        vb_core::policy::RuntimePolicy::Relaxed,
        parallel_in_flight_budget(2),
    ));
    let mut evidence = EvidenceCollector::new();
    let result = Shard::drive_state_with_manual_gates(&mut state, 100, 0, &mut evidence);
    proptest::prop_assert!(matches!(result, Ok(RuntimeSignal::AwaitingWait)));
    Ok(())
}

#[test]
fn drive_state_without_admitted_budget_ignores_parallel_count()
-> proptest::test_runner::TestCaseResult {
    let workflow = parallel_together_workflow().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("parallel together workflow builds")
    })?;
    let run = RunId::new(732);
    let mut state = crate::shard::helpers::make_run_state(workflow, run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run state builds"))?;
    let mut evidence = EvidenceCollector::new();
    let result = Shard::drive_state_with_manual_gates(&mut state, 100, 0, &mut evidence);
    proptest::prop_assert!(matches!(result, Ok(RuntimeSignal::AwaitingWait)));
    Ok(())
}
fn timer_entry_budget(max_timer_entries: u32) -> AggregateResourceBudget {
    AggregateResourceBudget {
        max_steps_executable: 100,
        max_action_tickets: 10,
        max_parallel_in_flight: 10,
        max_retries_per_action: 10,
        max_gather_pages: 10,
        max_gather_items: 10,
        max_for_each_iterations: 10,
        max_together_branches: 10,
        max_repeat_attempts: 10,
        max_run_time_seconds: 100,
        max_result_bytes: 100,
        max_total_slots_written: 100,
        max_timer_entries,
        max_trace_events: 100,
        max_queue_depth: 100,
        max_journal_batch_bytes: 100,
        max_ipc_payload_bytes: 100,
        max_blob_bytes: 100,
        max_input_bytes: 100,
        max_step_budget_per_tick: 100,
        max_transitions_per_tick: 100,
        max_open_gates: 10,
        max_signal_subscriptions: 10,
        max_incident_emissions: 100,
        max_transitions: 100,
        max_journal_bytes_total: 100,
        max_value_store_entries: 100,
        max_cost_units: 100,
    }
}

fn timer_wait_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_deadline = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let wait = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::WaitUntil {
            deadline_slot: SlotIdx::ZERO,
        },
        None,
        Some(StepIdx::new(2)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("timer_wait_budget"),
        digest: WorkflowDigest::from_bytes([9; 32]),
        nodes: Box::from([set_deadline, wait, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(10)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

fn timer_ask_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_prompt = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let set_timeout = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(1),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(2)),
    );
    let ask = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::Ask {
            prompt: SlotIdx::ZERO,
            timeout_slot: Some(SlotIdx::new(1)).into(),
        },
        Some(vb_core::ids::SlotIdx::new(2)),
        Some(StepIdx::new(3)),
    );
    let resume = vb_core::workflow::node(
        StepIdx::new(3),
        CompiledNodeKind::AskResume {
            answer: SlotIdx::new(2),
        },
        None,
        Some(StepIdx::new(4)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(4),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(2),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("timer_ask_budget"),
        digest: WorkflowDigest::from_bytes([8; 32]),
        nodes: Box::from([set_prompt, set_timeout, ask, resume, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([
            ConstValue::Symbol(vb_core::ids::SymbolId::new(1)),
            ConstValue::I64(10),
        ]),
        slot_count: 3,
        symbols_count: 2,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

#[test]
fn drive_state_fails_when_timer_entries_exceed_admitted_limit() -> Result<(), String> {
    let Some(workflow) = timer_wait_workflow() else {
        return Err("the test could not be set up".to_owned());
    };
    let run = RunId::new(720);
    let digest = workflow.digest();
    let Some(mut state) = crate::shard::helpers::make_run_state(workflow, run) else {
        return Err("the test could not be set up".to_owned());
    };
    state.admission = Some(RunAdmission::with_budget(
        digest,
        run,
        CapabilitySet::empty(),
        vb_core::policy::RuntimePolicy::Relaxed,
        timer_entry_budget(0),
    ));
    let mut evidence = EvidenceCollector::new();
    let result = Shard::drive_state_with_manual_gates(&mut state, 100, 0, &mut evidence);
    assert!(matches!(
        result,
        Err(RuntimeEngineError::Core(EngineError::BudgetExceeded {
            budget: "timer_entries",
            limit: 0,
        }))
    ));
    Ok(())
}
