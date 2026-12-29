#![forbid(unsafe_code)]
use velvet_ballistics_workspace_tests::try_assert_eq;

#[path = "vb_vt2f_direct_runtime_api_acceptance/source_ask.rs"]
mod source_ask;
#[path = "vb_vt2f_direct_runtime_api_acceptance/source_layout.rs"]
mod source_layout;
#[path = "vb_vt2f_direct_runtime_api_acceptance/source_wait.rs"]
mod source_wait;

use std::sync::Arc;

use vb_core::action::{
    ActionContract, ActionFailure, ActionFailureCode, ActionName, ActionOutputReady, ActionTicket,
    Idempotency, RetryPolicy, RetrySafety, SideEffect,
};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::ids::{ActionId, ConstIdx, RunId, SeqNo, SlotIdx, StepIdx};
use vb_core::policy::RuntimePolicy;
use vb_core::value::{ConstValue, SlotValue, Taint};
use vb_core::workflow::{
    CompiledNodeKind, CompiledWorkflow, Deadline, NodeContinuation, NodeOutput,
};
use vb_runtime::journal::{RuntimeJournalEvent, VolatileRuntimeJournal};
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::{AskAnswer, AskTicket, InspectResponse, ShardConfig};
use vb_runtime::trace::TraceEvent;
use vb_runtime::{RuntimeError, RuntimeResult};

const DIRECT_API_TARGET: &str =
    "crates/workspace_tests/tests/vb_vt2f_direct_runtime_api_acceptance.rs";

#[path = "common/mod.rs"]
mod common;

use common::runtime_fixture::{relaxed_config, run_one_tick, shard_count};
use common::workflow_fixture::{
    action_then_finish_workflow, finished_workflow, node, workflow_from_parts,
};

fn strict_config() -> ShardConfig {
    ShardConfig {
        policy: RuntimePolicy::Strict,
        ..relaxed_config()
    }
}

fn trace_starved_config() -> ShardConfig {
    ShardConfig {
        trace_capacity: 1,
        ..relaxed_config()
    }
}

fn ask_then_finish_workflow() -> Result<CompiledWorkflow, String> {
    workflow_from_parts(
        "vt2f_ask_then_finish",
        0x23,
        Box::from([
            node(
                0,
                Some(0),
                Some(1),
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(0),
                },
            ),
            node(
                1,
                Some(1),
                Some(2),
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(1),
                },
            ),
            node(
                2,
                Some(2),
                Some(3),
                CompiledNodeKind::Ask {
                    prompt: SlotIdx::ZERO,
                    timeout_slot: Some(SlotIdx::new(1)).into(),
                },
            ),
            node(
                3,
                None,
                Some(4),
                CompiledNodeKind::AskResume {
                    answer: SlotIdx::new(2),
                },
            ),
            node(
                4,
                None,
                None,
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(2),
                },
            ),
        ]),
        Box::from([ConstValue::I64(11), ConstValue::I64(30)]),
        3,
        Box::new([]),
    )
}

fn required_capability(action: ActionId) -> Capability {
    Capability::new(Box::from("vt2f.contract.required"), action)
}

fn action_contract(action: ActionId, output_slots: u16) -> ActionContract {
    ActionContract {
        id: action,
        name: ActionName::from_static_infallible("test-action"),
        input_slot_count: 1,
        output_slot_count: output_slots,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: if output_slots == 0 {
            Box::from([])
        } else {
            Box::from([required_capability(action)])
        },
    }
}

fn action_contracts_through(action: ActionId, output_slots: u16) -> Box<[ActionContract]> {
    let target = action.get();
    let mut contracts = Vec::new();
    let mut id = 0u16;
    while id <= target {
        let current = ActionId::new(id);
        let outputs = if id == target { output_slots } else { 0 };
        contracts.push(action_contract(current, outputs));
        id = id.saturating_add(1);
    }
    contracts.into_boxed_slice()
}

fn action_grants(action: ActionId) -> CapabilitySet {
    CapabilitySet::from_grants(Box::from([required_capability(action)]))
}

fn submit_action_workflow(
    runtime: &Runtime,
    run: RunId,
    workflow: CompiledWorkflow,
) -> RuntimeResult<()> {
    let action = ActionId::new(7);
    runtime.submit_direct_with_inputs_grants_and_contracts(
        run,
        workflow,
        Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        action_grants(action),
        action_contracts_through(action, 1),
    )
}

fn action_ticket(run: RunId, action: ActionId) -> ActionTicket {
    ActionTicket {
        run,
        step: StepIdx::ZERO,
        seq: SeqNo::ZERO,
        action,
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 1,
        fencing_token: 0,
    }
}

fn action_output(value: SlotValue, taint: Taint) -> ActionOutputReady {
    let encoded = postcard::to_allocvec(&value)
        .map_err(|_| 8)
        .unwrap_or_else(|_| vec![0]);
    ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value,
        taint,
        encoded_len: u32::try_from(encoded.len()).unwrap_or(u32::MAX),
    }
}

fn absent_result_handles() -> [SlotValue; 4] {
    [
        SlotValue::List(vb_core::ListId::new(99)),
        SlotValue::Object(vb_core::ObjectId::new(99)),
        SlotValue::Blob(vb_core::BlobId::new(99)),
        SlotValue::Symbol(vb_core::SymbolId::new(99)),
    ]
}

fn ask_answer(ticket: AskTicket, value: SlotValue, taint: Taint) -> AskAnswer {
    AskAnswer {
        ticket,
        answer_slot: SlotIdx::new(2),
        value,
        taint,
        encoded_len: 8,
    }
}

fn encoded(value: &SlotValue) -> Result<Vec<u8>, String> {
    postcard::to_allocvec(value).map_err(|err| format!("postcard encode failed: {err:?}"))
}

fn journal_events(journal: &VolatileRuntimeJournal) -> Result<Vec<RuntimeJournalEvent>, String> {
    journal
        .snapshot()
        .map_err(|err| format!("journal snapshot failed: {err:?}"))
}

fn trace_events(runtime: &Runtime, run: RunId) -> Result<Vec<TraceEvent>, String> {
    runtime
        .list_events(run)
        .map_err(|err| format!("list_events({run:?}) failed: {err:?}"))
}

fn count_events_for_run(events: &[TraceEvent], run: RunId) -> usize {
    events.iter().filter(|event| event.run_id() == run).count()
}

#[test]
fn test_direct_api_submit_to_finish_returns_result_and_taint() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(1001);
    let expected_value = SlotValue::Bool(true);
    let expected_bytes = encoded(&expected_value)?;

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("vt2f_finished", 0x21)?),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;

    try_assert_eq!(runtime.counters_snapshot().runs_completed, 1)?;
    try_assert_eq!(runtime.list_active_runs(8, None), Vec::new())?;
    try_assert_eq!(
        runtime.list_events(run),
        Ok(vec![
            TraceEvent::RunSubmitted { run },
            TraceEvent::StepStarted {
                run,
                step: StepIdx::ZERO
            },
            TraceEvent::SlotWritten {
                run,
                slot: SlotIdx::ZERO,
                value: expected_bytes.clone()
            },
            TraceEvent::StepStarted {
                run,
                step: StepIdx::new(1)
            },
            TraceEvent::RunFinished { run },
        ])
    )?;
    let events = journal_events(&journal)?;
    let expected_slot_event = RuntimeJournalEvent::SlotWritten {
        run,
        slot: SlotIdx::ZERO,
        value: expected_bytes,
        taint: Taint::Clean,
        extra: None,
    };
    try_assert_eq!(events.contains(&expected_slot_event), true)?;
    try_assert_eq!(
        events.contains(&RuntimeJournalEvent::RunFinished {
            run,
            result: SlotIdx::ZERO,
            attempt: 1,
        }),
        true
    )?;
    Ok(())
}

#[test]
fn test_direct_api_inspect_known_and_unknown_run_returns_exact_state() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(1002);
    let absent = RunId::new(9002);
    try_assert_eq!(
        submit_action_workflow(
            &runtime,
            run,
            action_then_finish_workflow(
                "vt2f_action_then_finish",
                0x22,
                ActionId::new(7),
                Some(1)
            )?
        ),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;

    try_assert_eq!(
        runtime.snapshot_run(absent, 777),
        Ok(InspectResponse::NotFound {
            run: absent,
            correlation: 777
        })
    )?;
    try_assert_eq!(
        runtime.snapshot_run(run, 778),
        Ok(InspectResponse::Found(vb_runtime::shard::InspectSnapshot {
            run,
            correlation: 778,
            pc: StepIdx::ZERO,
            executed: 0,
        }))
    )?;
    try_assert_eq!(runtime.inspect_run(run, 779), Ok(()))?;
    run_one_tick(&mut runtime)?;

    try_assert_eq!(
        runtime
            .list_active_runs(8, None)
            .iter()
            .map(|summary| summary.run_id)
            .collect::<Vec<_>>(),
        vec![run]
    )?;
    try_assert_eq!(
        runtime.take_inspect_response(run),
        Ok(Some(InspectResponse::Found(
            vb_runtime::shard::InspectSnapshot {
                run,
                correlation: 779,
                pc: StepIdx::ZERO,
                executed: 0,
            }
        )))
    )?;
    Ok(())
}

#[test]
fn test_direct_api_cancel_known_run_records_cancellation() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(1003);
    try_assert_eq!(
        submit_action_workflow(
            &runtime,
            run,
            action_then_finish_workflow(
                "vt2f_action_then_finish",
                0x22,
                ActionId::new(7),
                Some(1)
            )?
        ),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;
    run_one_tick(&mut runtime)?;

    try_assert_eq!(runtime.counters_snapshot().runs_failed, 1)?;
    try_assert_eq!(runtime.list_active_runs(8, None), Vec::new())?;
    try_assert_eq!(
        runtime.snapshot_run(run, 55),
        Ok(InspectResponse::NotFound {
            run,
            correlation: 55
        })
    )?;
    try_assert_eq!(
        trace_events(&runtime, run)?.contains(&TraceEvent::RunCancelled { run }),
        true
    )?;
    try_assert_eq!(
        journal_events(&journal)?.contains(&RuntimeJournalEvent::RunCancelled {
            run,
            reason: None,
            attempt: 1
        }),
        true
    )?;
    Ok(())
}

#[test]
fn test_direct_api_action_completion_resumes_correct_run() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(1004);
    let unrelated = RunId::new(2004);
    try_assert_eq!(
        submit_action_workflow(
            &runtime,
            run,
            action_then_finish_workflow(
                "vt2f_action_then_finish",
                0x22,
                ActionId::new(7),
                Some(1)
            )?
        ),
        Ok(())
    )?;
    try_assert_eq!(
        submit_action_workflow(
            &runtime,
            unrelated,
            action_then_finish_workflow(
                "vt2f_action_then_finish",
                0x22,
                ActionId::new(7),
                Some(1)
            )?
        ),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;
    run_one_tick(&mut runtime)?;
    let unrelated_before = runtime.snapshot_run(unrelated, 44);
    let unrelated_events_before = trace_events(&runtime, unrelated)?;
    let expected_value = SlotValue::I64(4242);
    let expected_taint = Taint::DerivedFromSecret;
    let expected_bytes = encoded(&expected_value)?;

    let ticket = runtime
        .lookup_pending_action_ticket(run, 0)
        .ok_or("suspended action must have a runtime-issued ticket")?;
    for value in absent_result_handles() {
        for submit in [
            Runtime::complete_action_with_output,
            Runtime::complete_action_from_ipc,
        ] {
            try_assert_eq!(
                submit(&mut runtime, ticket, action_output(value, Taint::Clean)),
                Err(RuntimeError::InvalidActionCompletion)
            )?;
        }
    }
    try_assert_eq!(
        runtime.complete_action_with_output(ticket, action_output(expected_value, expected_taint)),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;
    try_assert_eq!(runtime.counters_snapshot().runs_completed, 1)?;
    try_assert_eq!(runtime.snapshot_run(unrelated, 44), unrelated_before)?;
    try_assert_eq!(trace_events(&runtime, unrelated)?, unrelated_events_before)?;
    try_assert_eq!(
        trace_events(&runtime, run)?.contains(&TraceEvent::ActionCompleted {
            run,
            step: StepIdx::ZERO
        }),
        true
    )?;
    let expected_slot_event = RuntimeJournalEvent::SlotWritten {
        run,
        slot: SlotIdx::new(1),
        value: expected_bytes,
        taint: expected_taint,
        extra: None,
    };
    try_assert_eq!(
        journal_events(&journal)?.contains(&expected_slot_event),
        true
    )?;

    try_assert_eq!(
        runtime.complete_action_with_output(
            action_ticket(unrelated, ActionId::new(99)),
            action_output(SlotValue::I64(9), Taint::Clean)
        ),
        Err(RuntimeError::InvalidActionCompletion)
    )?;
    try_assert_eq!(runtime.tick_all(), Ok(true))?;
    try_assert_eq!(runtime.snapshot_run(unrelated, 44), unrelated_before)?;
    try_assert_eq!(trace_events(&runtime, unrelated)?, unrelated_events_before)?;
    Ok(())
}

#[test]
fn test_direct_api_action_failure_records_typed_failure() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(1005);
    try_assert_eq!(
        submit_action_workflow(
            &runtime,
            run,
            action_then_finish_workflow(
                "vt2f_action_then_finish",
                0x22,
                ActionId::new(7),
                Some(1)
            )?
        ),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;
    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: RetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };

    let ticket = runtime
        .lookup_pending_action_ticket(run, 0)
        .ok_or("suspended action must have a runtime-issued ticket")?;
    try_assert_eq!(runtime.fail_action(ticket, failure), Ok(()))?;
    run_one_tick(&mut runtime)?;

    try_assert_eq!(runtime.counters_snapshot().runs_failed, 1)?;
    try_assert_eq!(runtime.counters_snapshot().runs_completed, 0)?;
    try_assert_eq!(
        trace_events(&runtime, run)?.contains(&TraceEvent::ActionFailed {
            run,
            step: StepIdx::ZERO,
            code: ActionFailureCode::Timeout,
        }),
        true
    )?;
    Ok(())
}

#[test]
fn test_direct_api_action_failure_rejects_wrong_run_ticket_without_mutating_unrelated_run()
-> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let unrelated = RunId::new(2505);
    let absent = RunId::new(9505);
    let mut parts =
        action_then_finish_workflow("vt2f_action_then_finish", 0x22, ActionId::new(7), Some(1))?
            .to_parts();
    parts.nodes.first_mut().ok_or("missing action")?.retry =
        Some(vb_core::workflow::CompiledRetryPolicy {
            max_attempts: 2,
            delay_ms: 0,
        });
    let workflow = CompiledWorkflow::try_from_parts(parts).map_err(|e| format!("{e:?}"))?;
    try_assert_eq!(
        submit_action_workflow(&runtime, unrelated, workflow),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;
    let unrelated_before = runtime.snapshot_run(unrelated, 505);
    let unrelated_events_before = trace_events(&runtime, unrelated)?;
    let counters_before = runtime.counters_snapshot();
    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: RetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };

    let issued = runtime
        .lookup_pending_action_ticket(unrelated, 0)
        .ok_or("missing issued ticket")?;
    try_assert_eq!(
        runtime.fail_action(
            ActionTicket {
                run: absent,
                ..issued
            },
            failure.clone()
        ),
        Err(RuntimeError::RunNotFound)
    )?;
    try_assert_eq!(
        runtime.fail_action(
            ActionTicket {
                action: ActionId::new(99),
                ..issued
            },
            failure.clone()
        ),
        Err(RuntimeError::InvalidActionCompletion)
    )?;

    let tick_result = runtime.tick_all();

    try_assert_eq!(runtime.snapshot_run(unrelated, 505), unrelated_before)?;
    try_assert_eq!(trace_events(&runtime, unrelated)?, unrelated_events_before)?;
    try_assert_eq!(runtime.counters_snapshot(), counters_before)?;
    try_assert_eq!(
        runtime
            .list_active_runs(8, None)
            .iter()
            .map(|summary| summary.run_id)
            .collect::<Vec<_>>(),
        vec![unrelated]
    )?;
    try_assert_eq!(tick_result, Ok(true))?;
    try_assert_eq!(
        runtime.lookup_pending_action_ticket(unrelated, 0),
        Some(issued)
    )?;
    try_assert_eq!(
        runtime.fail_action(
            issued,
            ActionFailure {
                retry_policy: RetryPolicy::Retryable,
                ..failure.clone()
            }
        ),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;
    let next = runtime
        .lookup_pending_action_ticket(unrelated, 0)
        .ok_or("missing retry")?;
    try_assert_eq!(next.attempt, 2)?;
    let retry_before = runtime.snapshot_run(unrelated, 506);
    let retry_events = trace_events(&runtime, unrelated)?;
    try_assert_eq!(
        runtime.fail_action(issued, failure.clone()),
        Err(RuntimeError::StaleAttempt {
            incoming: 1,
            current: 2
        })
    )?;
    run_one_tick(&mut runtime)?;
    try_assert_eq!(runtime.snapshot_run(unrelated, 506), retry_before)?;
    try_assert_eq!(trace_events(&runtime, unrelated)?, retry_events)?;
    try_assert_eq!(
        runtime.lookup_pending_action_ticket(unrelated, 0),
        Some(next)
    )?;
    try_assert_eq!(runtime.fail_action(next, failure), Ok(()))?;
    run_one_tick(&mut runtime)?;
    try_assert_eq!(runtime.counters_snapshot().runs_failed, 1)?;
    Ok(())
}

#[test]
fn test_direct_api_answer_ask_resumes_suspended_run() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(1006);
    try_assert_eq!(
        runtime.submit_direct(run, ask_then_finish_workflow()?),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;
    let answer_value = SlotValue::I64(6060);
    let answer_taint = Taint::DerivedFromSecret;
    let answer_bytes = encoded(&answer_value)?;
    let ticket = runtime
        .lookup_pending_ask_ticket(run, StepIdx::new(2))
        .ok_or("suspended ask must have a runtime-issued ticket")?;
    for value in absent_result_handles() {
        let mut forged = ask_answer(ticket, value, Taint::Clean);
        forged.encoded_len = u32::try_from(encoded(&value)?.len()).map_err(|e| e.to_string())?;
        for submit in [Runtime::answer_ask, Runtime::answer_ask_from_ipc] {
            try_assert_eq!(
                submit(&runtime, forged),
                Err(RuntimeError::InvalidActionCompletion)
            )?;
        }
    }
    let answer = ask_answer(ticket, answer_value, answer_taint);

    try_assert_eq!(runtime.answer_ask(answer), Ok(()))?;
    run_one_tick(&mut runtime)?;

    try_assert_eq!(runtime.counters_snapshot().runs_completed, 1)?;
    try_assert_eq!(
        trace_events(&runtime, run)?.contains(&TraceEvent::AskAnswered {
            run,
            step: StepIdx::new(2),
            slot: SlotIdx::new(2)
        }),
        true
    )?;
    let expected_slot_event = RuntimeJournalEvent::SlotWritten {
        run,
        slot: SlotIdx::new(2),
        value: answer_bytes,
        taint: answer_taint,
        extra: None,
    };
    try_assert_eq!(
        journal_events(&journal)?.contains(&expected_slot_event),
        true
    )?;
    try_assert_eq!(
        runtime.snapshot_run(run, 66),
        Ok(InspectResponse::NotFound {
            run,
            correlation: 66
        })
    )?;
    Ok(())
}

#[test]
fn test_direct_api_answer_ask_rejects_stale_ticket_without_mutating_unrelated_run()
-> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let stale = RunId::new(1606);
    let unrelated = RunId::new(2606);
    try_assert_eq!(
        runtime.submit_direct(stale, ask_then_finish_workflow()?),
        Ok(())
    )?;
    try_assert_eq!(
        submit_action_workflow(
            &runtime,
            unrelated,
            action_then_finish_workflow(
                "vt2f_action_then_finish",
                0x22,
                ActionId::new(7),
                Some(1)
            )?
        ),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;
    let stale_ticket = runtime
        .lookup_pending_ask_ticket(stale, StepIdx::new(2))
        .ok_or("suspended ask must have a runtime-issued ticket")?;
    try_assert_eq!(
        runtime.answer_ask(ask_answer(
            stale_ticket,
            SlotValue::I64(6060),
            Taint::DerivedFromSecret,
        )),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;
    run_one_tick(&mut runtime)?;
    try_assert_eq!(
        runtime.snapshot_run(stale, 606),
        Ok(InspectResponse::NotFound {
            run: stale,
            correlation: 606
        })
    )?;
    let unrelated_before = runtime.snapshot_run(unrelated, 607);
    let unrelated_events_before = trace_events(&runtime, unrelated)?;
    let active_before = runtime
        .list_active_runs(8, None)
        .iter()
        .map(|summary| summary.run_id)
        .collect::<Vec<_>>();
    let counters_before = runtime.counters_snapshot();

    try_assert_eq!(
        runtime.answer_ask(ask_answer(
            stale_ticket,
            SlotValue::I64(6060),
            Taint::DerivedFromSecret
        )),
        Err(RuntimeError::InvalidActionCompletion)
    )?;

    try_assert_eq!(runtime.snapshot_run(unrelated, 607), unrelated_before)?;
    try_assert_eq!(trace_events(&runtime, unrelated)?, unrelated_events_before)?;
    try_assert_eq!(
        runtime
            .list_active_runs(8, None)
            .iter()
            .map(|summary| summary.run_id)
            .collect::<Vec<_>>(),
        active_before
    )?;
    try_assert_eq!(runtime.counters_snapshot(), counters_before)?;
    Ok(())
}

#[test]
fn test_direct_api_answer_ask_rejects_stale_ticket_when_terminal_trace_was_evicted()
-> Result<(), String> {
    let mut runtime =
        Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, trace_starved_config())
            .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let stale = RunId::new(1616);
    let unrelated = RunId::new(2616);
    try_assert_eq!(
        runtime.submit_direct(stale, ask_then_finish_workflow()?),
        Ok(())
    )?;
    try_assert_eq!(
        submit_action_workflow(
            &runtime,
            unrelated,
            action_then_finish_workflow(
                "vt2f_action_then_finish",
                0x22,
                ActionId::new(7),
                Some(1)
            )?
        ),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;
    let stale_ticket = runtime
        .lookup_pending_ask_ticket(stale, StepIdx::new(2))
        .ok_or("suspended ask must have a runtime-issued ticket")?;
    try_assert_eq!(
        runtime.answer_ask(ask_answer(
            stale_ticket,
            SlotValue::I64(6160),
            Taint::DerivedFromSecret,
        )),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;
    run_one_tick(&mut runtime)?;
    try_assert_eq!(
        runtime.snapshot_run(stale, 616),
        Ok(InspectResponse::NotFound {
            run: stale,
            correlation: 616
        })
    )?;
    try_assert_eq!(
        trace_events(&runtime, stale)?,
        vec![TraceEvent::RunFinished { run: stale }]
    )?;
    // The trace holds one event, so the next run pushes the end of this one out.
    try_assert_eq!(
        runtime.submit_direct(RunId::new(3616), ask_then_finish_workflow()?),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;
    try_assert_eq!(trace_events(&runtime, stale)?, Vec::new())?;
    let unrelated_before = runtime.snapshot_run(unrelated, 617);
    let unrelated_events_before = trace_events(&runtime, unrelated)?;
    let active_before = runtime
        .list_active_runs(8, None)
        .iter()
        .map(|summary| summary.run_id)
        .collect::<Vec<_>>();
    let counters_before = runtime.counters_snapshot();

    let answer_result = runtime.answer_ask(ask_answer(
        stale_ticket,
        SlotValue::I64(6160),
        Taint::DerivedFromSecret,
    ));

    try_assert_eq!(answer_result, Err(RuntimeError::InvalidActionCompletion))?;
    try_assert_eq!(runtime.snapshot_run(unrelated, 617), unrelated_before)?;
    try_assert_eq!(trace_events(&runtime, unrelated)?, unrelated_events_before)?;
    try_assert_eq!(
        runtime
            .list_active_runs(8, None)
            .iter()
            .map(|summary| summary.run_id)
            .collect::<Vec<_>>(),
        active_before
    )?;
    try_assert_eq!(runtime.counters_snapshot(), counters_before)?;
    Ok(())
}

#[test]
fn test_direct_api_answer_ask_rejects_answer_slot_mismatch_without_mutating_unrelated_run()
-> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let unrelated = RunId::new(2607);
    try_assert_eq!(
        runtime.submit_direct(unrelated, ask_then_finish_workflow()?),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;
    let ticket = runtime
        .lookup_pending_ask_ticket(unrelated, StepIdx::new(2))
        .ok_or("suspended ask must have a runtime-issued ticket")?;
    let unrelated_before = runtime.snapshot_run(unrelated, 608);
    let unrelated_events_before = trace_events(&runtime, unrelated)?;
    let active_before = runtime
        .list_active_runs(8, None)
        .iter()
        .map(|summary| summary.run_id)
        .collect::<Vec<_>>();
    let counters_before = runtime.counters_snapshot();

    let mut invalid_answer = ask_answer(ticket, SlotValue::I64(6061), Taint::Clean);
    invalid_answer.answer_slot = SlotIdx::new(1);
    try_assert_eq!(
        runtime.answer_ask(invalid_answer),
        Err(RuntimeError::InvalidActionCompletion)
    )?;

    try_assert_eq!(runtime.tick_all(), Ok(true))?;
    try_assert_eq!(runtime.snapshot_run(unrelated, 608), unrelated_before)?;
    try_assert_eq!(trace_events(&runtime, unrelated)?, unrelated_events_before)?;
    try_assert_eq!(
        runtime
            .list_active_runs(8, None)
            .iter()
            .map(|summary| summary.run_id)
            .collect::<Vec<_>>(),
        active_before
    )?;
    try_assert_eq!(runtime.counters_snapshot(), counters_before)?;
    Ok(())
}

#[test]
fn test_direct_api_list_events_and_drain_trace_have_exact_semantics() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run_a = RunId::new(1007);
    let run_b = RunId::new(2007);
    try_assert_eq!(
        runtime.submit_direct(run_a, finished_workflow("vt2f_finished", 0x21)?),
        Ok(())
    )?;
    try_assert_eq!(
        runtime.submit_direct(run_b, finished_workflow("vt2f_finished", 0x21)?),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;
    run_one_tick(&mut runtime)?;

    let first_a = trace_events(&runtime, run_a)?;
    let second_a = trace_events(&runtime, run_a)?;
    let first_b = trace_events(&runtime, run_b)?;
    let drained = runtime.drain_trace();
    let post_drain = runtime.drain_trace();

    try_assert_eq!(first_a, second_a)?;
    try_assert_eq!(first_a.iter().all(|event| event.run_id() == run_a), true)?;
    try_assert_eq!(first_b.iter().all(|event| event.run_id() == run_b), true)?;
    try_assert_eq!(count_events_for_run(&drained, run_a), first_a.len())?;
    try_assert_eq!(count_events_for_run(&drained, run_b), first_b.len())?;
    try_assert_eq!(post_drain, Vec::new())?;
    Ok(())
}

#[test]
fn test_direct_api_health_and_shutdown_equivalent_behavior() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(1008);
    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("vt2f_finished", 0x21)?),
        Ok(())
    )?;
    let pre_metrics = runtime.collect_metrics();

    try_assert_eq!(pre_metrics.runs_active, 0)?;
    try_assert_eq!(
        pre_metrics
            .shards
            .first()
            .map(|shard| shard.command_queue_depth),
        Some(1)
    )?;
    try_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()))?;

    try_assert_eq!(runtime.counters_snapshot().runs_completed, 1)?;
    try_assert_eq!(runtime.tick_all(), Ok(false))?;
    try_assert_eq!(runtime.tick_all(), Ok(false))?;
    try_assert_eq!(
        runtime.submit_direct(RunId::new(9008), finished_workflow("vt2f_finished", 0x21)?),
        Err(RuntimeError::ShutdownInProgress)
    )?;
    try_assert_eq!(runtime.tick_all(), Ok(false))?;
    try_assert_eq!(runtime.counters_snapshot().runs_submitted, 1)?;
    Ok(())
}

#[test]
fn test_direct_api_rejects_submission_when_accepted_artifact_required() -> Result<(), String> {
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, strict_config())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let workflow = finished_workflow("vt2f_finished", 0x21)?;
    let digest = workflow.digest();
    let run = RunId::new(1009);

    let submission = runtime.submit_direct(run, workflow);

    try_assert_eq!(
        submission,
        Err(RuntimeError::AdmissionArtifactNotFound { digest }),
        "SCN-VT2F-009 master/code drift: master lines 3310-3345 require AdmissionRequired-equivalent rejection before raw direct execution; current public submit_direct must not accept run {run:?} without accepted artifact"
    )?;
    try_assert_eq!(runtime.list_active_runs(8, None), Vec::new())?;
    Ok(())
}

#[test]
fn test_direct_api_evidence_target_constant_matches_catalog_contract() {
    assert_eq!(
        DIRECT_API_TARGET,
        "crates/workspace_tests/tests/vb_vt2f_direct_runtime_api_acceptance.rs"
    );
}

#[path = "vb_vt2f_direct_runtime_api_acceptance/wrong_run_ask.rs"]
mod wrong_run_ask;
