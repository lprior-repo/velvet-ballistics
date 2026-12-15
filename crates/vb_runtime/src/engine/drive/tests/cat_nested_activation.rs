#![forbid(unsafe_code)]

mod fixture;
use super::common::mkr;
use crate::engine::drive::drive_deterministic_full;
use crate::engine::types::{
    EvidenceCollector, EvidenceEvent, RetryPolicy, RuntimeEngineError, RuntimeSignal,
};
use crate::primitives::collect::CollectStates;
use fixture::build_nested_loop_workflow;
use vb_core::capability::CapabilitySet;
use vb_core::engine::{EngineError, StepBudget};
use vb_core::frame::{RunFrame, StepState};
use vb_core::ids::{SlotIdx, StepIdx};
use vb_core::value::{SlotValue, Taint};
use vb_core::value_store::ValueStore;
use vb_core::workflow::CompiledWorkflow;

fn checked<T, E: std::fmt::Debug>(r: Result<T, E>) -> Result<T, String> {
    r.map_err(|e| format!("{e:?}"))
}

fn drive_phase(
    wf: &CompiledWorkflow,
    run: &mut RunFrame,
    store: &mut ValueStore,
    evidence: &mut EvidenceCollector,
    collect: &mut CollectStates,
    steps: u64,
) -> Result<RuntimeSignal, RuntimeEngineError> {
    let mut budget = StepBudget::new(steps);
    drive_deterministic_full(
        wf,
        run,
        &mut budget,
        store,
        &[],
        RetryPolicy::NEVER,
        evidence,
        collect,
        &CapabilitySet::empty(),
        1,
    )
}

fn setup_run_and_store() -> Result<(RunFrame, ValueStore), String> {
    let run = mkr(8, 6).map_err(|e| format!("{e:?}"))?;
    let store = ValueStore::new();
    Ok((run, store))
}

fn write_source_list(
    run: &mut RunFrame,
    store: &mut ValueStore,
) -> Result<vb_core::ids::ListId, String> {
    let list_id = store
        .insert_list(Box::from([SlotValue::I64(7), SlotValue::I64(9)]))
        .map_err(|e| format!("{e:?}"))?;
    run.write_slot_with_taint(SlotIdx::new(0), SlotValue::List(list_id), Taint::Secret)
        .map_err(|e| format!("{e:?}"))?;
    Ok(list_id)
}

fn start_count(evidence: &[EvidenceEvent], step: u16) -> usize {
    evidence
        .iter()
        .filter(|e| {
            matches!(
                e,
                EvidenceEvent::StepStarted { step: s } if s.get() == step
            )
        })
        .count()
}

fn assert_outer_entry_evidence(
    evidence: Vec<EvidenceEvent>,
    run: &RunFrame,
    store: &ValueStore,
    source: vb_core::ListId,
) -> proptest::test_runner::TestCaseResult {
    proptest::prop_assert_eq!(
        checked(run.read_slot(SlotIdx::ZERO))
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        &SlotValue::List(source)
    );
    let cursor_value = *checked(run.read_slot(SlotIdx::new(2)))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let SlotValue::List(cursor) = cursor_value else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "outer cursor must be a list",
        ));
    };
    proptest::prop_assert_eq!(
        checked(store.list(cursor)).map_err(proptest::test_runner::TestCaseError::fail)?,
        &[SlotValue::I64(i64::from(source.get())), SlotValue::I64(1)]
    );
    proptest::prop_assert_eq!(
        evidence,
        vec![
            EvidenceEvent::StepStarted {
                step: StepIdx::ZERO
            },
            EvidenceEvent::SlotWritten {
                slot: SlotIdx::new(2),
                value: cursor_value,
                taint: Taint::Secret,
                extra: None
            },
            EvidenceEvent::StepSucceeded {
                step: StepIdx::ZERO,
                output: Some(SlotIdx::new(2))
            },
            EvidenceEvent::StepStarted {
                step: StepIdx::new(1)
            },
            EvidenceEvent::StepSucceeded {
                step: StepIdx::new(1),
                output: None
            },
        ]
    );
    Ok(())
}

fn drive_enter_inner(
    take_inner: bool,
) -> Result<
    (
        CompiledWorkflow,
        RunFrame,
        ValueStore,
        EvidenceCollector,
        CollectStates,
    ),
    proptest::test_runner::TestCaseError,
> {
    let wf = build_nested_loop_workflow().map_err(proptest::test_runner::TestCaseError::fail)?;
    let source_before = wf.to_parts();
    let (mut run, mut store) =
        setup_run_and_store().map_err(proptest::test_runner::TestCaseError::fail)?;
    let source = write_source_list(&mut run, &mut store)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    run.write_slot_with_taint(SlotIdx::new(5), SlotValue::Bool(!take_inner), Taint::Clean)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    let mut evidence = EvidenceCollector::new();
    let mut collect = CollectStates::new();
    checked(drive_phase(
        &wf,
        &mut run,
        &mut store,
        &mut evidence,
        &mut collect,
        2,
    ))
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(run.pc(), StepIdx::new(2));
    proptest::prop_assert_eq!(wf.to_parts(), source_before);
    assert_outer_entry_evidence(evidence.drain(), &run, &store, source)?;
    Ok((wf, run, store, evidence, collect))
}

#[test]
fn test_skipped_pending_nested_region_allows_outer_rearm() -> proptest::test_runner::TestCaseResult
{
    let wf = build_nested_loop_workflow().map_err(proptest::test_runner::TestCaseError::fail)?;
    let source_before = wf.to_parts();
    let (mut run, mut store) =
        setup_run_and_store().map_err(proptest::test_runner::TestCaseError::fail)?;
    let source_list_id = write_source_list(&mut run, &mut store)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    checked(run.write_slot_with_taint(SlotIdx::new(5), SlotValue::Bool(true), Taint::Clean))
        .map_err(proptest::test_runner::TestCaseError::fail)?;

    let mut evidence = EvidenceCollector::new();
    let mut collect = CollectStates::new();
    let signal = drive_phase(&wf, &mut run, &mut store, &mut evidence, &mut collect, 3)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    proptest::prop_assert_eq!(signal, RuntimeSignal::StepBudgetExhausted);
    proptest::prop_assert_eq!(run.pc(), StepIdx::new(1));

    proptest::prop_assert_eq!(
        run.step_state(StepIdx::new(0))
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?,
        StepState::Succeeded
    );
    for id in [1u16, 2, 3, 4, 5, 6] {
        proptest::prop_assert_eq!(
            run.step_state(StepIdx::new(id))
                .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?,
            StepState::Pending
        );
    }

    let item = run
        .read_slot(SlotIdx::new(1))
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    proptest::prop_assert_eq!(*item, SlotValue::I64(9));
    proptest::prop_assert_eq!(
        run.read_taint(SlotIdx::new(1))
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?,
        Taint::Secret
    );

    let iter = run
        .read_slot(SlotIdx::new(2))
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    let iter_id = match *iter {
        SlotValue::List(id) => id,
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected List, got {other:?}"
            )));
        }
    };
    proptest::prop_assert_eq!(
        run.read_taint(SlotIdx::new(2))
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?,
        Taint::Secret
    );

    let iter_items = store
        .list(iter_id)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    proptest::prop_assert_eq!(
        iter_items,
        &[
            SlotValue::I64(i64::from(source_list_id.get())),
            SlotValue::I64(2),
        ]
    );

    let source = run
        .read_slot(SlotIdx::new(0))
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    let source_id = match *source {
        SlotValue::List(id) => id,
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected List, got {other:?}"
            )));
        }
    };
    proptest::prop_assert_eq!(source_id, source_list_id);
    proptest::prop_assert_eq!(
        run.read_taint(SlotIdx::new(0))
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?,
        Taint::Secret
    );

    let source_items = store
        .list(source_list_id)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    proptest::prop_assert_eq!(source_items, &[SlotValue::I64(7), SlotValue::I64(9)]);
    proptest::prop_assert_eq!(wf.to_parts(), source_before);

    Ok(())
}

#[test]
fn test_entered_nested_start_activates_before_effects() -> proptest::test_runner::TestCaseResult {
    let (wf, mut run, mut store, mut evidence, mut collect) = drive_enter_inner(true)?;
    let source_before = wf.to_parts();

    let signal = drive_phase(&wf, &mut run, &mut store, &mut evidence, &mut collect, 1)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    proptest::prop_assert_eq!(signal, RuntimeSignal::StepBudgetExhausted);
    proptest::prop_assert_eq!(run.pc(), StepIdx::new(3));
    proptest::prop_assert_eq!(
        run.step_state(StepIdx::new(2))
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?,
        StepState::Succeeded
    );
    proptest::prop_assert_eq!(wf.to_parts(), source_before);
    let slot = SlotIdx::new(3);
    let step = StepIdx::new(2);
    proptest::prop_assert_eq!(
        evidence.drain(),
        vec![
            EvidenceEvent::StepStarted { step },
            EvidenceEvent::SlotWritten {
                slot,
                value: *run.read_slot(slot)?,
                taint: run.read_taint(slot)?,
                extra: None,
            },
            EvidenceEvent::StepSucceeded {
                step,
                output: Some(slot)
            },
        ]
    );

    Ok(())
}

#[test]
fn test_inner_body_and_control_activate() -> proptest::test_runner::TestCaseResult {
    let (wf, mut run, mut store, mut evidence, mut collect) = drive_enter_inner(true)?;
    let source_before = wf.to_parts();

    let signal = drive_phase(&wf, &mut run, &mut store, &mut evidence, &mut collect, 7)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    proptest::prop_assert_eq!(signal, RuntimeSignal::StepBudgetExhausted);
    proptest::prop_assert_eq!(run.pc(), StepIdx::new(6));
    for id in [2u16, 3, 4, 5] {
        proptest::prop_assert_eq!(
            run.step_state(StepIdx::new(id))
                .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?,
            StepState::Succeeded
        );
    }
    let events = evidence.drain();
    proptest::prop_assert_eq!(start_count(&events, 2), 1);
    proptest::prop_assert_eq!(start_count(&events, 3), 2);
    proptest::prop_assert_eq!(start_count(&events, 5), 2);
    proptest::prop_assert_eq!(wf.to_parts(), source_before);

    Ok(())
}

#[test]
fn test_outer_rearm_resets_inner_region_between_items() -> proptest::test_runner::TestCaseResult {
    let (wf, mut run, mut store, mut evidence, mut collect) = drive_enter_inner(true)?;
    let source_before = wf.to_parts();

    let signal = drive_phase(&wf, &mut run, &mut store, &mut evidence, &mut collect, 8)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    proptest::prop_assert_eq!(signal, RuntimeSignal::StepBudgetExhausted);
    proptest::prop_assert_eq!(run.pc(), StepIdx::new(1));
    for id in [1u16, 2, 3, 4, 5, 6] {
        proptest::prop_assert_eq!(
            run.step_state(StepIdx::new(id))
                .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?,
            StepState::Pending
        );
    }
    let events = evidence.drain();
    proptest::prop_assert_eq!(start_count(&events, 2), 1);
    proptest::prop_assert_eq!(start_count(&events, 3), 2);
    proptest::prop_assert_eq!(start_count(&events, 5), 2);
    proptest::prop_assert_eq!(start_count(&events, 6), 1);
    proptest::prop_assert_eq!(wf.to_parts(), source_before);

    Ok(())
}

#[test]
fn test_nested_loops_complete_once_per_outer_item() -> proptest::test_runner::TestCaseResult {
    let (wf, mut run, mut store, mut evidence, mut collect) = drive_enter_inner(true)?;
    let source_before = wf.to_parts();

    let signal = drive_phase(&wf, &mut run, &mut store, &mut evidence, &mut collect, 100)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    proptest::prop_assert!(matches!(signal, RuntimeSignal::Finished(_)));
    let events = evidence.drain();
    proptest::prop_assert_eq!(start_count(&events, 1), 1);
    proptest::prop_assert_eq!(start_count(&events, 2), 2);
    proptest::prop_assert_eq!(start_count(&events, 3), 4);
    proptest::prop_assert_eq!(start_count(&events, 5), 4);
    proptest::prop_assert_eq!(start_count(&events, 6), 2);
    proptest::prop_assert_eq!(wf.to_parts(), source_before);

    Ok(())
}

#[test]
fn test_zero_budget_preserves_precedence_at_nested_start() -> proptest::test_runner::TestCaseResult
{
    let (wf, mut run, mut store, mut evidence, mut collect) = drive_enter_inner(true)?;
    let source_before = wf.to_parts();

    let before = run.clone();
    let signal = drive_phase(&wf, &mut run, &mut store, &mut evidence, &mut collect, 0)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    proptest::prop_assert_eq!(signal, RuntimeSignal::StepBudgetExhausted);
    proptest::prop_assert_eq!(run, before);
    proptest::prop_assert_eq!(wf.to_parts(), source_before);
    proptest::prop_assert_eq!(evidence.drain(), Vec::<EvidenceEvent>::new());

    Ok(())
}

#[test]
fn test_nested_loop_outer_repeat_completes() -> proptest::test_runner::TestCaseResult {
    let wf = checked(build_nested_loop_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let (mut run, mut store) =
        setup_run_and_store().map_err(proptest::test_runner::TestCaseError::fail)?;
    let source = write_source_list(&mut run, &mut store)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    checked(run.write_slot_with_taint(SlotIdx::new(5), SlotValue::Bool(false), Taint::Clean))
        .map_err(proptest::test_runner::TestCaseError::fail)?;

    let mut evidence = EvidenceCollector::new();
    let mut collect = CollectStates::new();
    let signal = checked(drive_phase(
        &wf,
        &mut run,
        &mut store,
        &mut evidence,
        &mut collect,
        100,
    ))
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(signal, RuntimeSignal::Finished(SlotValue::List(source)));

    let started = evidence
        .drain()
        .iter()
        .filter(|e| matches!(e, crate::engine::types::EvidenceEvent::StepStarted { .. }))
        .count();
    proptest::prop_assert_eq!(started, 20);

    Ok(())
}

#[test]
fn test_nested_loop_taint_preserved_across_iterations() -> proptest::test_runner::TestCaseResult {
    let wf = checked(build_nested_loop_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let (mut run, mut store) =
        setup_run_and_store().map_err(proptest::test_runner::TestCaseError::fail)?;
    write_source_list(&mut run, &mut store).map_err(proptest::test_runner::TestCaseError::fail)?;
    checked(run.write_slot_with_taint(SlotIdx::new(5), SlotValue::Bool(false), Taint::Clean))
        .map_err(proptest::test_runner::TestCaseError::fail)?;

    let mut evidence = EvidenceCollector::new();
    let mut collect = CollectStates::new();
    checked(drive_phase(
        &wf,
        &mut run,
        &mut store,
        &mut evidence,
        &mut collect,
        100,
    ))
    .map_err(proptest::test_runner::TestCaseError::fail)?;

    let _iter = checked(run.read_slot(SlotIdx::new(2)))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(
        checked(run.read_taint(SlotIdx::new(2)))
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        Taint::Secret
    );

    let source = checked(run.read_slot(SlotIdx::new(0)))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let source_id = match *source {
        SlotValue::List(id) => id,
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected List, got {:?}",
                other
            )));
        }
    };
    let source_items =
        checked(store.list(source_id)).map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(source_items, &[SlotValue::I64(7), SlotValue::I64(9)]);
    proptest::prop_assert_eq!(
        checked(run.read_taint(SlotIdx::new(0)))
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        Taint::Secret
    );

    Ok(())
}

#[test]
fn test_nested_loop_exact_step_count() -> proptest::test_runner::TestCaseResult {
    let wf = checked(build_nested_loop_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let (mut run, mut store) =
        setup_run_and_store().map_err(proptest::test_runner::TestCaseError::fail)?;
    write_source_list(&mut run, &mut store).map_err(proptest::test_runner::TestCaseError::fail)?;
    checked(run.write_slot_with_taint(SlotIdx::new(5), SlotValue::Bool(false), Taint::Clean))
        .map_err(proptest::test_runner::TestCaseError::fail)?;

    let mut evidence = EvidenceCollector::new();
    let mut collect = CollectStates::new();
    checked(drive_phase(
        &wf,
        &mut run,
        &mut store,
        &mut evidence,
        &mut collect,
        100,
    ))
    .map_err(proptest::test_runner::TestCaseError::fail)?;

    let events = evidence.drain();
    let step_started = events
        .iter()
        .filter(|e| matches!(e, crate::engine::types::EvidenceEvent::StepStarted { .. }))
        .count();
    let step_succeeded = events
        .iter()
        .filter(|e| matches!(e, crate::engine::types::EvidenceEvent::StepSucceeded { .. }))
        .count();

    proptest::prop_assert_eq!(step_started, step_succeeded);
    proptest::prop_assert_eq!(step_started, 20);
    Ok(())
}

#[test]
fn completed_outer_control_cannot_authorize_an_unfinished_inner_repeat()
-> proptest::test_runner::TestCaseResult {
    let wf = checked(build_nested_loop_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let (mut run, mut store) =
        setup_run_and_store().map_err(proptest::test_runner::TestCaseError::fail)?;
    write_source_list(&mut run, &mut store).map_err(proptest::test_runner::TestCaseError::fail)?;
    checked(run.write_slot_with_taint(SlotIdx::new(5), SlotValue::Bool(false), Taint::Clean))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut evidence = EvidenceCollector::new();
    let mut collect = CollectStates::new();
    checked(drive_phase(
        &wf,
        &mut run,
        &mut store,
        &mut evidence,
        &mut collect,
        3,
    ))
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    checked(run.mark_succeeded(StepIdx::new(6)))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    checked(run.set_pc(StepIdx::new(1))).map_err(proptest::test_runner::TestCaseError::fail)?;
    let before = run.clone();
    let result =
        super::super::loop_rearm::loop_body_rearm(&wf, &mut run, StepIdx::new(6), StepIdx::new(1));
    proptest::prop_assert!(
        matches!(
            result,
            Err(RuntimeEngineError::Core(
                EngineError::InvalidCompiledWorkflow {
                    reason: "nested loop region not consistently completed"
                }
            ))
        ),
        "assertion failed: {}",
        stringify!(matches!(
            result,
            Err(RuntimeEngineError::Core(
                EngineError::InvalidCompiledWorkflow {
                    reason: "nested loop region not consistently completed"
                }
            ))
        ))
    );
    proptest::prop_assert_eq!(run, before);
    Ok(())
}

fn expect_core_reason(
    r: Result<RuntimeSignal, RuntimeEngineError>,
    reason: &str,
) -> Result<(), String> {
    match r {
        Err(RuntimeEngineError::Core(EngineError::InvalidCompiledWorkflow { reason: actual }))
            if actual == reason =>
        {
            Ok(())
        }
        other => Err(format!("unexpected error: {other:?}")),
    }
}

#[test]
fn test_entered_nested_start_allowed() -> proptest::test_runner::TestCaseResult {
    let wf = checked(build_nested_loop_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let source_before = wf.to_parts();
    let (mut run, mut store) =
        setup_run_and_store().map_err(proptest::test_runner::TestCaseError::fail)?;
    let source = write_source_list(&mut run, &mut store)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    checked(run.write_slot_with_taint(SlotIdx::new(5), SlotValue::Bool(false), Taint::Clean))
        .map_err(proptest::test_runner::TestCaseError::fail)?;

    let mut evidence = EvidenceCollector::new();
    let mut collect = CollectStates::new();
    let signal = checked(drive_phase(
        &wf,
        &mut run,
        &mut store,
        &mut evidence,
        &mut collect,
        2,
    ))
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(signal, RuntimeSignal::StepBudgetExhausted);
    proptest::prop_assert_eq!(run.pc(), StepIdx::new(2));

    assert_outer_entry_evidence(evidence.drain(), &run, &store, source)?;

    let signal = checked(drive_phase(
        &wf,
        &mut run,
        &mut store,
        &mut evidence,
        &mut collect,
        50,
    ))
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(signal, RuntimeSignal::Finished(SlotValue::List(source)));

    proptest::prop_assert_eq!(wf.to_parts(), source_before);
    Ok(())
}

#[test]
fn test_restored_cached_inner_body_and_control_reject_before_effects()
-> proptest::test_runner::TestCaseResult {
    let wf = checked(build_nested_loop_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let source_before = wf.to_parts();
    let (mut run, mut store) =
        setup_run_and_store().map_err(proptest::test_runner::TestCaseError::fail)?;
    let source = write_source_list(&mut run, &mut store)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    checked(run.write_slot_with_taint(SlotIdx::new(5), SlotValue::Bool(false), Taint::Clean))
        .map_err(proptest::test_runner::TestCaseError::fail)?;

    let mut evidence = EvidenceCollector::new();
    let mut collect = CollectStates::new();
    checked(drive_phase(
        &wf,
        &mut run,
        &mut store,
        &mut evidence,
        &mut collect,
        2,
    ))
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(run.pc(), StepIdx::new(2));

    assert_outer_entry_evidence(evidence.drain(), &run, &store, source)?;
    for step_id in [3u16, 4, 5] {
        let mut test_run = run.clone();
        checked(test_run.set_pc(StepIdx::new(step_id)))
            .map_err(proptest::test_runner::TestCaseError::fail)?;

        let before = test_run.clone();
        let result = drive_phase(
            &wf,
            &mut test_run,
            &mut store,
            &mut evidence,
            &mut collect,
            1,
        );
        expect_core_reason(result, "containing loop region start not succeeded")
            .map_err(proptest::test_runner::TestCaseError::fail)?;
        proptest::prop_assert_eq!(test_run, before);
        proptest::prop_assert_eq!(&wf.to_parts(), &source_before);
        proptest::prop_assert_eq!(evidence.drain(), Vec::<EvidenceEvent>::new());
    }

    Ok(())
}
