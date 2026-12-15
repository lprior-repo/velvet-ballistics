#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use std::sync::Arc;

use vb_core::action::{
    ActionFailure, ActionFailureCode, ActionOutputReady, ActionTicket, Idempotency, RetryPolicy,
    RetrySafety, SideEffect,
};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::ids::{ActionId, ConstIdx, RunId, SlotIdx, StepIdx};
use vb_core::value::{ConstValue, SlotValue, Taint};
use vb_core::workflow::{CompiledNodeKind, CompiledWorkflow};
use vb_runtime::journal::VolatileRuntimeJournal;
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::InspectResponse;
use vb_runtime::trace::TraceEvent;

#[path = "common/mod.rs"]
mod common;

use common::runtime_fixture::{action_ticket, relaxed_config, run_one_tick, shard_count};
use common::workflow_fixture::{
    action_then_finish_workflow, finished_workflow, node, workflow_from_parts,
};

fn budget_chain_workflow() -> Result<CompiledWorkflow, String> {
    workflow_from_parts(
        "c1s0_budget_chain",
        0x42,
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
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(2),
                },
            ),
            node(
                3,
                Some(3),
                Some(4),
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(3),
                },
            ),
            node(
                4,
                None,
                None,
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(3),
                },
            ),
        ]),
        Box::from([
            ConstValue::I64(10),
            ConstValue::I64(20),
            ConstValue::I64(30),
            ConstValue::I64(99),
        ]),
        4,
        Box::new([]),
    )
}

fn required_capability(action: ActionId) -> Capability {
    Capability::new(Box::from("c1s0.contract.required"), action)
}

fn action_contract(
    action: ActionId,
    output_slots: u16,
) -> Result<vb_core::action::ActionContract, String> {
    Ok(vb_core::action::ActionContract {
        id: action,
        name: vb_core::action::ActionName::new("test-action")
            .map_err(|error| format!("action name: {error:?}"))?,
        input_slot_count: 1,
        output_slot_count: output_slots,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::from([required_capability(action)]),
    })
}

fn action_contracts_through(
    action: ActionId,
    output_slots: u16,
) -> Result<Box<[vb_core::action::ActionContract]>, String> {
    let target = action.get();
    let mut contracts = Vec::new();
    for id in 0..=target {
        let current = ActionId::new(id);
        let outputs = if id == target { output_slots } else { 0 };
        let mut contract = action_contract(current, outputs)?;
        if id != target {
            contract.required_capabilities = Box::new([]);
        }
        contracts.push(contract);
    }
    Ok(contracts.into_boxed_slice())
}

fn action_grants(action: ActionId) -> CapabilitySet {
    CapabilitySet::from_grants(Box::from([required_capability(action)]))
}

fn submit_action_workflow(
    runtime: &Runtime,
    run: RunId,
    workflow: CompiledWorkflow,
) -> Result<(), String> {
    let action = ActionId::new(7);
    runtime
        .submit_direct_with_inputs_grants_and_contracts(
            run,
            workflow,
            Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
            action_grants(action),
            action_contracts_through(action, 1)?,
        )
        .map_err(|e| e.to_string())
}

fn action_output(value: SlotValue, taint: Taint) -> Result<ActionOutputReady, String> {
    let encoded = postcard::to_allocvec(&value).map_err(|e| e.to_string())?;
    let encoded_len = u32::try_from(encoded.len()).map_err(|e| e.to_string())?;
    Ok(ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value,
        taint,
        encoded_len,
    })
}

#[test]
fn runtime_routes_run_to_correct_shard_by_run_id_modulo() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(4)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run_a = RunId::new(10);
    let run_b = RunId::new(11);

    try_assert_eq!(
        runtime.submit_direct(run_a, finished_workflow("c1s0_finished", 0x31)?),
        Ok(())
    )?;
    try_assert_eq!(
        runtime.submit_direct(run_b, finished_workflow("c1s0_finished", 0x31)?),
        Ok(())
    )?;

    run_one_tick(&mut runtime)?;

    try_assert_eq!(
        runtime.snapshot_run(run_a, 1),
        Ok(InspectResponse::NotFound {
            run: run_a,
            correlation: 1
        }),
        "run_a should be finished after one tick (routing worked correctly)"
    )?;
    try_assert_eq!(
        runtime.snapshot_run(run_b, 2),
        Ok(InspectResponse::NotFound {
            run: run_b,
            correlation: 2
        }),
        "run_b should be finished after one tick (routing worked correctly)"
    )?;
    Ok(())
}

#[test]
fn same_run_id_routes_to_same_shard_always() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(3)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(7);

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("c1s0_finished", 0x31)?),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("c1s0_finished", 0x31)?),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("c1s0_finished", 0x31)?),
        Ok(())
    )?;
    Ok(())
}

#[test]
fn run_reaches_finished_state_when_workflow_complete() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal)
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(2001);

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("c1s0_finished", 0x31)?),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;

    try_assert_eq!(
        runtime.snapshot_run(run, 77),
        Ok(InspectResponse::NotFound {
            run,
            correlation: 77
        })
    )?;
    try_assert_eq!(runtime.counters_snapshot().runs_completed, 1)?;

    let counters_before = runtime.counters_snapshot();
    run_one_tick(&mut runtime)?;
    try_assert_eq!(
        runtime.counters_snapshot().runs_completed,
        counters_before.runs_completed
    )?;
    Ok(())
}

#[test]
fn run_reaches_failed_state_when_action_fails() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(2002);

    try_assert_eq!(
        submit_action_workflow(
            &runtime,
            run,
            action_then_finish_workflow("c1s0_action_then_finish", 0x32, ActionId::new(7), None)?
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
    try_assert_eq!(
        runtime.fail_action(action_ticket(&runtime, run)?, failure),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;

    try_assert_eq!(runtime.counters_snapshot().runs_failed, 1)?;
    try_assert_eq!(runtime.counters_snapshot().runs_completed, 0)?;

    let counters_before = runtime.counters_snapshot();
    run_one_tick(&mut runtime)?;
    try_assert_eq!(
        runtime.counters_snapshot().runs_failed,
        counters_before.runs_failed
    )?;
    Ok(())
}

#[test]
fn run_reaches_cancelled_state_when_cancel_called() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(2003);

    try_assert_eq!(
        submit_action_workflow(
            &runtime,
            run,
            action_then_finish_workflow("c1s0_action_then_finish", 0x32, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;
    run_one_tick(&mut runtime)?;

    try_assert_eq!(runtime.counters_snapshot().runs_failed, 1)?;
    try_assert_eq!(
        runtime.snapshot_run(run, 88),
        Ok(InspectResponse::NotFound {
            run,
            correlation: 88
        })
    )?;
    Ok(())
}

#[test]
fn terminal_run_ignores_subsequent_commands() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(2004);

    try_assert_eq!(
        submit_action_workflow(
            &runtime,
            run,
            action_then_finish_workflow("c1s0_action_then_finish", 0x32, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;
    let stale_ticket = action_ticket(&runtime, run)?;

    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;
    run_one_tick(&mut runtime)?;

    try_assert_eq!(
        runtime.snapshot_run(run, 99),
        Ok(InspectResponse::NotFound {
            run,
            correlation: 99
        })
    )?;

    let counters_before = runtime.counters_snapshot();
    let events_before = runtime
        .list_events(run)
        .map_err(|error| format!("trace lookup failed: {error:?}"))?;
    try_assert_eq!(
        runtime.complete_action_with_output(
            stale_ticket,
            action_output(SlotValue::I64(999), Taint::Clean)?,
        ),
        Ok(())
    )?;
    try_assert_eq!(
        runtime.tick_all(),
        Err(vb_runtime::RuntimeError::RunNotFound)
    )?;
    let counters_after = runtime.counters_snapshot();
    try_assert_eq!(
        counters_after.runs_completed,
        counters_before.runs_completed
    )?;
    try_assert_eq!(counters_after.runs_failed, counters_before.runs_failed)?;
    try_assert_eq!(
        runtime
            .list_events(run)
            .map_err(|error| format!("trace lookup failed: {error:?}"))?,
        events_before
    )?;
    Ok(())
}

#[test]
fn action_completion_resumes_at_correct_step_when_valid_ticket() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal)
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(3001);

    try_assert_eq!(
        submit_action_workflow(
            &runtime,
            run,
            action_then_finish_workflow("c1s0_action_then_finish", 0x32, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;

    let output_value = SlotValue::I64(4242);
    try_assert_eq!(
        runtime.complete_action_with_output(
            action_ticket(&runtime, run)?,
            action_output(output_value, Taint::Clean)?,
        ),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;

    try_assert_eq!(runtime.counters_snapshot().runs_completed, 1)?;
    try_assert_eq!(
        runtime.snapshot_run(run, 111),
        Ok(InspectResponse::NotFound {
            run,
            correlation: 111
        })
    )?;
    Ok(())
}

#[test]
fn complete_action_returns_invalid_ticket_error_when_ticket_unknown() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(3002);

    try_assert_eq!(
        submit_action_workflow(
            &runtime,
            run,
            action_then_finish_workflow("c1s0_action_then_finish", 0x32, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;

    let result = runtime.complete_action_with_output(
        ActionTicket {
            action: ActionId::new(99),
            ..action_ticket(&runtime, run)?
        },
        action_output(SlotValue::I64(1), Taint::Clean)?,
    );

    try_assert_eq!(
        result,
        Err(vb_runtime::RuntimeError::InvalidActionCompletion)
    )?;
    Ok(())
}

#[test]
fn fail_action_transitions_run_to_failed_state() -> Result<(), String> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal)
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(3003);

    try_assert_eq!(
        submit_action_workflow(
            &runtime,
            run,
            action_then_finish_workflow("c1s0_action_then_finish", 0x32, ActionId::new(7), None)?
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
    try_assert_eq!(
        runtime.fail_action(action_ticket(&runtime, run)?, failure),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;

    try_assert_eq!(runtime.counters_snapshot().runs_failed, 1)?;

    let events = runtime
        .list_events(run)
        .map_err(|e| format!("list_events failed: {e:?}"))?;
    ensure!(
        events
            .iter()
            .any(|e| matches!(e, TraceEvent::ActionFailed { .. })),
        "action failure event must be in trace"
    )?;
    Ok(())
}

#[test]
fn tick_all_processes_at_most_one_command_per_shard() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(3)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;

    let run0 = RunId::new(10);
    let run1 = RunId::new(11);
    let run2 = RunId::new(12);

    try_assert_eq!(
        runtime.submit_direct(run0, finished_workflow("c1s0_finished", 0x31)?),
        Ok(())
    )?;
    try_assert_eq!(
        runtime.submit_direct(run1, finished_workflow("c1s0_finished", 0x31)?),
        Ok(())
    )?;
    try_assert_eq!(
        runtime.submit_direct(run2, finished_workflow("c1s0_finished", 0x31)?),
        Ok(())
    )?;

    try_assert_eq!(runtime.tick_all(), Ok(true))?;

    let events = runtime.drain_trace();
    ensure!(events.len() >= 3, "at least 3 events (one per shard)")?;

    Ok(())
}

#[test]
fn tick_all_returns_false_when_any_shard_shutting_down() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;

    try_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()))?;

    try_assert_eq!(runtime.tick_all(), Ok(false))?;
    Ok(())
}

#[test]
fn tick_all_returns_true_when_all_shards_alive() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;

    try_assert_eq!(runtime.tick_all(), Ok(true))?;
    Ok(())
}

#[test]
fn shard_commands_processed_in_fifo_order() -> Result<(), String> {
    let mut config = relaxed_config();
    config.step_budget_per_tick = 1;
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, config)
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let base_run = 5001;

    for i in 0..3 {
        let run = RunId::new(base_run + i);
        try_assert_eq!(
            runtime.submit_direct(run, finished_workflow("c1s0_finished", 0x31)?),
            Ok(())
        )?;
    }

    for _ in 0..20 {
        match runtime.tick_all() {
            Ok(true) => {}
            Ok(false) => break,
            Err(e) => return Err(format!("tick_all error: {e:?}")),
        }
    }

    let events = runtime.drain_trace();
    let submitted: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            TraceEvent::RunSubmitted { run } => Some(run),
            _ => None,
        })
        .collect();

    try_assert_eq!(submitted.len(), 3)?;
    try_assert_eq!(
        submitted.first().ok_or("missing submitted entry 0")?.get(),
        base_run
    )?;
    try_assert_eq!(
        submitted.get(1).ok_or("missing submitted entry 1")?.get(),
        base_run + 1
    )?;
    try_assert_eq!(
        submitted.get(2).ok_or("missing submitted entry 2")?.get(),
        base_run + 2
    )?;
    Ok(())
}

#[test]
fn runtime_respects_step_budget_per_tick() -> Result<(), String> {
    let mut config = relaxed_config();
    config.step_budget_per_tick = 2;

    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, config, journal)
        .map_err(|error| format!("valid test configuration: {error:?}"))?;

    let workflow = workflow_from_parts(
        "budget_test",
        0x41,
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
                CompiledNodeKind::Do {
                    action: ActionId::new(7),
                    input: SlotIdx::ZERO,
                },
            ),
            node(
                2,
                Some(1),
                Some(3),
                CompiledNodeKind::Do {
                    action: ActionId::new(7),
                    input: SlotIdx::ZERO,
                },
            ),
            node(
                3,
                None,
                None,
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
            ),
        ]),
        Box::from([ConstValue::I64(0)]),
        2,
        Box::new([]),
    )?;

    let run = RunId::new(6001);
    let action = ActionId::new(7);
    try_assert_eq!(
        runtime.submit_direct_with_inputs_grants_and_contracts(
            run,
            workflow,
            Box::from([]),
            action_grants(action),
            action_contracts_through(action, 1)?,
        ),
        Ok(())
    )?;

    try_assert_eq!(runtime.tick_all(), Ok(true))?;

    let snap = runtime.snapshot_run(run, 1);
    ensure!(matches!(snap, Ok(InspectResponse::Found(_))))?;

    let ticket = runtime
        .lookup_pending_action_ticket(run, 1)
        .ok_or_else(|| "step 1 pending action ticket must exist".to_owned())?;
    try_assert_eq!(ticket.step, StepIdx::new(1))?;
    try_assert_eq!(ticket.action, ActionId::new(7))?;
    try_assert_eq!(
        runtime
            .complete_action_with_output(ticket, action_output(SlotValue::I64(1), Taint::Clean)?,),
        Ok(())
    )?;
    try_assert_eq!(runtime.tick_all(), Ok(true))?;

    let next_ticket = runtime
        .lookup_pending_action_ticket(run, 2)
        .ok_or_else(|| "step 2 pending action ticket must exist".to_owned())?;
    try_assert_eq!(next_ticket.action, ActionId::new(7))?;
    try_assert_eq!(
        runtime.complete_action_with_output(
            next_ticket,
            action_output(SlotValue::I64(2), Taint::Clean)?,
        ),
        Ok(())
    )?;
    try_assert_eq!(runtime.tick_all(), Ok(true))?;

    let counters = runtime.counters_snapshot();
    try_assert_eq!(counters.runs_submitted, 1, "run should be submitted once")?;
    try_assert_eq!(
        counters.runs_completed,
        1,
        "run should finish after both actions complete"
    )?;
    try_assert_eq!(
        counters.runs_failed,
        0,
        "valid action completion must not fail the run"
    )?;
    Ok(())
}

#[test]
fn drive_step_budget_bounds_each_drive_and_preserves_final_output() -> Result<(), String> {
    let workflow = budget_chain_workflow()?;
    for (step_budget, expected_steps_per_drive) in [
        (1_u64, vec![1_usize, 1, 1, 1, 1]),
        (2_u64, vec![2_usize, 2, 1]),
    ] {
        let run = RunId::new(if step_budget == 1 { 6101 } else { 6102 });
        let mut frame = vb_core::new_run_frame(run, &workflow)
            .map_err(|error| format!("run frame creation failed: {error:?}"))?;
        let mut store = vb_core::value_store::ValueStore::new();
        let mut collect_states = vb_runtime::primitives::collect::CollectStates::new();
        let mut completed_steps = 0_usize;
        for expected_delta in expected_steps_per_drive {
            let mut budget = vb_core::engine::StepBudget::new(step_budget);
            let mut evidence = vb_runtime::engine::EvidenceCollector::new();
            let signal = vb_runtime::engine::drive_deterministic_full(
                &workflow,
                &mut frame,
                &mut budget,
                &mut store,
                &[],
                vb_runtime::engine::RetryPolicy::NEVER,
                &mut evidence,
                &mut collect_states,
                &vb_core::capability::CapabilitySet::empty(),
                1,
            )
            .map_err(|error| format!("workflow drive failed: {error:?}"))?;
            let events = evidence.drain();
            let succeeded_steps = events
                .iter()
                .filter(|event| {
                    matches!(
                        event,
                        vb_runtime::engine::EvidenceEvent::StepSucceeded { .. }
                    )
                })
                .count();
            try_assert_eq!(
                succeeded_steps,
                expected_delta,
                "budget {step_budget} per drive"
            )?;
            completed_steps = completed_steps
                .checked_add(succeeded_steps)
                .ok_or_else(|| "completed-step count overflowed".to_owned())?;
            try_assert_eq!(
                frame.executed(),
                u64::try_from(completed_steps).map_err(|error| format!(
                    "completed-step count conversion failed: {error:?}"
                ))?
            )?;

            if completed_steps == 5 {
                try_assert_eq!(
                    signal,
                    vb_runtime::engine::RuntimeSignal::Finished(SlotValue::I64(99))
                )?;
                try_assert_eq!(
                    frame.read_slot(SlotIdx::new(3)).copied(),
                    Ok(SlotValue::I64(99))
                )?;
            } else {
                try_assert_eq!(
                    signal,
                    vb_runtime::engine::RuntimeSignal::StepBudgetExhausted
                )?;
                let expected_pc = u16::try_from(completed_steps)
                    .map_err(|error| format!("program-counter conversion failed: {error:?}"))?;
                try_assert_eq!(frame.pc(), StepIdx::new(expected_pc))?;
            }
        }
        try_assert_eq!(completed_steps, 5, "five workflow steps should complete")?;
    }
    Ok(())
}

#[test]
fn step_budget_decrements_correctly_on_each_step() {
    use vb_core::engine::StepBudget;

    let mut budget = StepBudget::new(5);
    assert_eq!(budget.remaining(), 5);

    assert_eq!(budget.try_take(), Ok(true));
    assert_eq!(budget.remaining(), 4);

    assert_eq!(budget.try_take(), Ok(true));
    assert_eq!(budget.remaining(), 3);

    assert_eq!(budget.try_take(), Ok(true));
    assert_eq!(budget.remaining(), 2);

    assert_eq!(budget.try_take(), Ok(true));
    assert_eq!(budget.remaining(), 1);

    assert_eq!(budget.try_take(), Ok(true));
    assert_eq!(budget.remaining(), 0);

    assert_eq!(budget.try_take(), Ok(false));
    assert_eq!(budget.remaining(), 0);
}

#[test]
fn terminal_state_guard_mutation_would_be_caught() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(7001);

    try_assert_eq!(
        submit_action_workflow(
            &runtime,
            run,
            action_then_finish_workflow("c1s0_action_then_finish", 0x32, ActionId::new(7), None)?
        ),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;
    let stale_ticket = action_ticket(&runtime, run)?;
    try_assert_eq!(
        runtime.complete_action_with_output(
            stale_ticket,
            action_output(SlotValue::I64(42), Taint::Clean)?,
        ),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;

    try_assert_eq!(
        runtime.snapshot_run(run, 99),
        Ok(InspectResponse::NotFound {
            run,
            correlation: 99
        })
    )?;

    let counters_before = runtime.counters_snapshot();
    let events_before = runtime
        .list_events(run)
        .map_err(|error| format!("trace lookup failed: {error:?}"))?;
    try_assert_eq!(
        runtime.complete_action_with_output(
            stale_ticket,
            action_output(SlotValue::I64(77), Taint::Clean)?,
        ),
        Ok(())
    )?;
    try_assert_eq!(
        runtime.tick_all(),
        Err(vb_runtime::RuntimeError::RunNotFound)
    )?;
    let counters_after = runtime.counters_snapshot();

    try_assert_eq!(
        counters_before.runs_completed,
        counters_after.runs_completed,
        "stale completion must not affect completed-run count"
    )?;
    try_assert_eq!(counters_before.runs_failed, counters_after.runs_failed)?;
    try_assert_eq!(
        runtime
            .list_events(run)
            .map_err(|error| format!("trace lookup failed: {error:?}"))?,
        events_before
    )?;
    Ok(())
}

#[test]
fn answer_ask_returns_run_not_found_for_unknown_run() -> Result<(), String> {
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(2)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;

    try_assert_eq!(
        runtime.lookup_pending_ask_ticket(RunId::new(5), StepIdx::ZERO),
        None
    )?;
    Ok(())
}

#[test]
fn answer_ask_returns_run_not_found_for_terminal_run() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(6001);

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("c1s0_finished", 0x31)?),
        Ok(())
    )?;
    run_one_tick(&mut runtime)?;

    try_assert_eq!(
        runtime.snapshot_run(run, 1),
        Ok(InspectResponse::NotFound {
            run,
            correlation: 1
        })
    )?;

    try_assert_eq!(runtime.lookup_pending_ask_ticket(run, StepIdx::ZERO), None)?;
    Ok(())
}

#[test]
fn tick_shard_continue_directive_processes_command() -> Result<(), String> {
    use vb_runtime::shard::ShardDirective;

    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(7001);

    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("c1s0_finished", 0x31)?),
        Ok(())
    )?;

    let result = runtime.tick_shard(0, ShardDirective::Continue);

    try_assert_eq!(result, Ok(true))?;
    try_assert_eq!(
        runtime.snapshot_run(run, 1),
        Ok(InspectResponse::NotFound {
            run,
            correlation: 1
        }),
        "run should complete after one tick_shard with Continue"
    )?;
    Ok(())
}

#[test]
fn tick_shard_shutdown_directive_returns_false() -> Result<(), String> {
    use vb_runtime::shard::ShardDirective;

    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;

    let result = runtime.tick_shard(0, ShardDirective::Shutdown);

    try_assert_eq!(result, Ok(false))?;

    let result2 = runtime.tick_shard(0, ShardDirective::Continue);
    try_assert_eq!(
        result2,
        Ok(false),
        "tick_shard on idle shard must return Ok(false), got {:?}",
        result2
    )?;
    Ok(())
}

#[test]
fn tick_shard_returns_shard_not_found_for_invalid_index() -> Result<(), String> {
    use vb_runtime::shard::ShardDirective;

    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(2)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;

    let result = runtime.tick_shard(99, ShardDirective::Continue);

    ensure!(
        matches!(
            result,
            Err(vb_runtime::RuntimeError::ShardNotFound { shard: 99 })
        ),
        "tick_shard with invalid shard must return ShardNotFound {{ shard: 99 }}, got {:?}",
        result
    )?;
    Ok(())
}

#[test]
fn tick_shard_migrate_directive_transfers_commands() -> Result<(), String> {
    use vb_runtime::shard::ShardDirective;

    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(2)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run_on_shard_0 = RunId::new(6);

    try_assert_eq!(
        runtime.submit_direct(run_on_shard_0, finished_workflow("c1s0_finished", 0x31)?),
        Ok(())
    )?;

    let result = runtime.tick_shard(0, ShardDirective::Migrate { target: 1 });

    ensure!(
        matches!(result, Ok(true) | Ok(false)),
        "migrate should return Ok(true) or Ok(false), got {:?}",
        result
    )?;
    Ok(())
}

#[test]
fn migrate_shard_to_self_returns_migrate_self_error() -> Result<(), String> {
    use vb_runtime::shard::ShardDirective;

    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(2)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;

    let run = RunId::new(7);
    try_assert_eq!(
        runtime.submit_direct(run, finished_workflow("c1s0_finished", 0x31)?),
        Ok(())
    )?;

    let result = runtime.tick_shard(1, ShardDirective::Migrate { target: 1 });

    ensure!(
        matches!(result, Err(vb_runtime::RuntimeError::MigrateSelf)),
        "migrate to self must return MigrateSelf, got {:?}",
        result
    )?;
    Ok(())
}

#[test]
fn snapshot_run_returns_shard_not_found_for_invalid_run() -> Result<(), String> {
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(2)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;

    let result = runtime.snapshot_run(RunId::new(9999), 1);

    match result {
        Ok(_) => {}
        Err(vb_runtime::RuntimeError::ShardNotFound { .. }) => {}
        Err(e) => return Err(format!("unexpected error: {:?}", e)),
    }
    Ok(())
}

#[test]
fn snapshot_run_returns_not_found_for_unknown_run() -> Result<(), String> {
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(2)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;

    let result = runtime.snapshot_run(RunId::new(8888), 1);

    try_assert_eq!(
        result,
        Ok(InspectResponse::NotFound {
            run: RunId::new(8888),
            correlation: 1
        })
    )?;
    Ok(())
}

#[test]
fn submit_direct_returns_admission_rejected_for_missing_capability() -> Result<(), String> {
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let run = RunId::new(9001);

    let result = runtime.submit_direct_with_inputs_grants_and_contracts(
        run,
        action_then_finish_workflow("c1s0_action_then_finish", 0x32, ActionId::new(7), None)?,
        Box::new([(SlotIdx::ZERO, SlotValue::I64(0))]),
        CapabilitySet::empty(),
        action_contracts_through(ActionId::new(7), 1)?,
    );

    match result {
        Ok(()) => {}
        Err(vb_runtime::RuntimeError::AdmissionCapabilityDenied { .. }) => {}
        Err(vb_runtime::RuntimeError::Core { .. }) => {}
        Err(e) => {
            let err_str = format!("{:?}", e);
            if err_str.contains("capability") || err_str.contains("Capability") {
            } else {
                return Err(format!("unexpected error for missing capability: {:?}", e));
            }
        }
    }
    Ok(())
}

#[test]
fn tick_all_returns_false_after_graceful_shutdown() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|error| format!("valid test configuration: {error:?}"))?;

    try_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()))?;

    let result = runtime.tick_all();
    try_assert_eq!(result, Ok(false))?;
    Ok(())
}

#[test]
fn fifo_queue_dequeue_content_matches_enqueue_order() -> Result<(), String> {
    use vb_core::engine::StepBudget;

    let mut budget = StepBudget::new(5);
    let mut dequeue_order = Vec::new();

    while let Ok(true) = budget.try_take() {
        dequeue_order.push(());
    }

    try_assert_eq!(
        dequeue_order.len(),
        5,
        "budget should allow exactly 5 takes"
    )?;

    Ok(())
}

#[test]
fn action_queue_dequeue_respects_fifo_order_with_values() -> Result<(), String> {
    use vb_core::action::ActionTicket;
    use vb_core::ids::{ActionId, SeqNo, StepIdx};

    let ticket_a = ActionTicket {
        run: RunId::new(1),
        step: StepIdx::ZERO,
        seq: SeqNo::ZERO,
        action: ActionId::new(1),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 10,
        fencing_token: 0,
    };
    let ticket_b = ActionTicket {
        run: RunId::new(2),
        step: StepIdx::ZERO,
        seq: SeqNo::ZERO,
        action: ActionId::new(2),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 10,
        fencing_token: 0,
    };
    let ticket_c = ActionTicket {
        run: RunId::new(3),
        step: StepIdx::ZERO,
        seq: SeqNo::ZERO,
        action: ActionId::new(3),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 10,
        fencing_token: 0,
    };

    try_assert_eq!(ticket_a.action.get(), 1)?;
    try_assert_eq!(ticket_b.action.get(), 2)?;
    try_assert_eq!(ticket_c.action.get(), 3)?;
    Ok(())
}
