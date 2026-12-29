#![forbid(unsafe_code)]

use super::*;
use crate::engine::drive::{DriveState, transitions::begin_drive_step};
use crate::engine::execute::{NodeDispatchContext, execute_node_deferred};

const SCOPE_ROWS: &str = include_str!("../../../../../tests/fixtures/concurrent_lane_scope.txt");

fn owner(step: Option<StepIdx>) -> String {
    step.map_or_else(|| "none".to_owned(), |id| id.get().to_string())
}

// Observe both edges directly: a correct restore can otherwise hide a broken enter.
fn scope_edges(parent: Option<StepIdx>, rows: &mut Vec<String>) {
    let mut state = DriveState::new();
    if let Some(id) = parent {
        assert_eq!(state.enter_concurrent_lane(id), None);
    }
    let saved = state.enter_concurrent_lane(StepIdx::ZERO);
    rows.push(format!(
        "Enter|{}|{}|{}",
        owner(parent),
        owner(saved),
        owner(state.active_concurrent_lane())
    ));
    state.restore_concurrent_lane(saved);
    assert_eq!(state.active_concurrent_lane(), parent);
}

// Exercise the production run_lane wrapper with an observable caller-owned
// DriveState. A fresh full driver alone would drop that state at each return.
fn dispatch(parent: Option<StepIdx>, grant: u64, fail: bool) -> TestResult<String> {
    let plan = fixed_group(!fail, fail, false)?;
    let mut run = RunFrame::new(
        RunId::new(1),
        StepIdx::ZERO,
        plan.node_count(),
        plan.slot_count(),
    )?;
    let mut state = DriveState::new();
    if let Some(id) = parent {
        check_assert_eq!(state.enter_concurrent_lane(id), None);
    }
    let mut full = run.clone();
    let mut budget = StepBudget::new(grant + 1);
    let mut evidence = EvidenceCollector::new();
    let step =
        begin_drive_step(&plan, &mut run, &mut budget, &mut evidence)?.ok_or("start denied")?;
    let result = execute_node_deferred(NodeDispatchContext {
        plan: &plan,
        run: &mut run,
        node: step.node,
        store: &mut ValueStore::new(),
        contracts: &[],
        retry_policy: RetryPolicy::NEVER,
        collect_states: &mut CollectStates::new(),
        granted: &CapabilitySet::empty(),
        state_run_attempt: 1,
        budget: Some(&mut budget),
        evidence: Some(&mut evidence),
        drive_state: Some(&mut state),
    });
    let outcome = match result {
        Ok(RuntimeSignal::Continue) => {
            check_assert_eq!(*run.read_slot(SlotIdx::new(2))?, SlotValue::I64(7));
            "value"
        }
        Ok(RuntimeSignal::StepBudgetExhausted) => "cut",
        Err(RuntimeEngineError::Core(vb_core::CoreError::DivisionByZero)) => "error",
        other => return Err(format!("unexpected dispatch: {other:?}").into()),
    };
    if parent.is_none() && !fail {
        // Exactly the start and lane grant. Even a successful lane must
        // yield at the join before the full driver can execute another step.
        let signal = drive_deterministic_full(
            &plan,
            &mut full,
            &mut StepBudget::new(grant + 1),
            &mut ValueStore::new(),
            &[],
            RetryPolicy::NEVER,
            &mut EvidenceCollector::new(),
            &mut CollectStates::new(),
            &CapabilitySet::empty(),
            1,
        )?;
        check_assert_eq!(signal, RuntimeSignal::StepBudgetExhausted);
        check_assert_eq!(full.pc(), run.pc());
        check_assert_eq!(full.slots_snapshot(), run.slots_snapshot());
    }
    Ok(format!(
        "Restore|{}|{grant}|{}|{outcome}|{}|{}|{}",
        owner(parent),
        u8::from(fail),
        run.pc().get(),
        budget.remaining(),
        owner(state.active_concurrent_lane())
    ))
}

#[test]
fn concurrent_lane_scope_replays_tlc_edges() -> TestResult<()> {
    let mut rows = Vec::new();
    for parent in [None, Some(StepIdx::new(7))] {
        scope_edges(parent, &mut rows);
        for grant in 0..=2 {
            for fail in [false, true] {
                rows.push(dispatch(parent, grant, fail)?);
            }
        }
    }
    rows.sort();
    check_assert_eq!(rows.join("\n"), SCOPE_ROWS.trim_end());
    Ok(())
}
