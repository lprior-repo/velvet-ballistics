#![forbid(unsafe_code)]

use crate::EngineSignal;
use crate::StepBudget;
use crate::errors::EngineError;
use crate::frame::RunFrame;
use crate::value_store::ValueStore;
use crate::workflow::CompiledWorkflow;

pub fn run_until_blocked(
    plan: &CompiledWorkflow,
    run: &mut RunFrame,
    mut budget: StepBudget,
    store: &mut ValueStore,
) -> Result<EngineSignal, EngineError> {
    drive_deterministic(plan, run, &mut budget, store)
}

pub fn drive_deterministic(
    plan: &CompiledWorkflow,
    run: &mut RunFrame,
    budget: &mut StepBudget,
    store: &mut ValueStore,
) -> Result<EngineSignal, EngineError> {
    drive_steps(budget, || super::step::step_once(plan, run, store))
}

fn drive_steps(
    budget: &mut StepBudget,
    mut step: impl FnMut() -> Result<EngineSignal, EngineError>,
) -> Result<EngineSignal, EngineError> {
    while budget.try_take()? {
        let signal = step()?;
        if !matches!(signal, EngineSignal::Continue) {
            return Ok(signal);
        }
    }
    Ok(EngineSignal::StepBudgetExhausted)
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(5)]
fn bounded_step_dispatch() {
    let limit: u8 = kani::any();
    kani::assume(limit <= 3);
    let stop: u8 = kani::any();
    let fail: bool = kani::any();
    let mut budget = StepBudget::new(u64::from(limit));
    let mut calls = 0u8;
    let result = drive_steps(&mut budget, || {
        calls += 1;
        if calls != stop {
            Ok(EngineSignal::Continue)
        } else if fail {
            Err(EngineError::DivisionByZero)
        } else {
            Ok(EngineSignal::AwaitingWait)
        }
    });
    let stopped = stop > 0 && stop <= limit;
    let consumed = if stopped { stop } else { limit };
    kani::assert(calls == consumed, "dispatch exactly the granted prefix");
    kani::assert(
        budget.remaining() == u64::from(limit - consumed),
        "dispatch accounts for stopping step",
    );
    let valid = match result {
        Ok(EngineSignal::StepBudgetExhausted) => !stopped,
        Ok(EngineSignal::AwaitingWait) => stopped && !fail,
        Err(EngineError::DivisionByZero) => stopped && fail,
        _ => false,
    };
    kani::assert(valid, "first noncontinue stops dispatch");
    kani::cover!(limit == 0 && calls == 0, "zero budget never calls step");
    kani::cover!(
        limit == 1 && calls == 1 && !stopped,
        "one step exhausts single grant"
    );
    kani::cover!(
        limit == 3 && calls == 2 && fail,
        "second step error preserves last grant"
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EngineSignal;
    use crate::ids::{ConstIdx, RunId, SlotIdx, StepIdx, WorkflowDigest};
    use crate::value::{ConstValue, SlotValue, Taint};
    use crate::workflow::{CompiledNodeKind, CompiledWorkflow, WorkflowParts, node};

    fn ensure_equal<T>(actual: T, expected: T) -> Result<(), String>
    where
        T: core::fmt::Debug + PartialEq,
    {
        if actual == expected {
            Ok(())
        } else {
            Err(format!("expected {expected:?}, found {actual:?}"))
        }
    }

    fn two_step_workflow(value: ConstValue) -> Result<CompiledWorkflow, String> {
        CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("run_loop_test"),
            digest: WorkflowDigest::from_bytes([0x99; 32]),
            nodes: vec![
                node(
                    StepIdx::new(0),
                    CompiledNodeKind::SetConst {
                        value: ConstIdx::new(0),
                    },
                    Some(SlotIdx::new(0)),
                    Some(StepIdx::new(1)),
                ),
                node(
                    StepIdx::new(1),
                    CompiledNodeKind::Finish {
                        result: SlotIdx::new(0),
                    },
                    None,
                    None,
                ),
            ]
            .into_boxed_slice(),
            expressions: Box::new([]),
            accessors: Box::new([]),
            constants: vec![value].into_boxed_slice(),
            slot_count: 1,
            symbols_count: 0,
            entry: StepIdx::new(0),
            resource_contract: crate::ResourceContract::DEFAULT,
            step_names: Box::new([]),
        })
        .map_err(|e| e.to_string())
    }

    fn test_frame(workflow: &CompiledWorkflow) -> Result<RunFrame, String> {
        RunFrame::new(
            RunId::new(1),
            workflow.entry(),
            workflow.node_count(),
            workflow.slot_count(),
        )
        .map_err(|e| e.to_string())
    }

    #[test]
    fn run_until_blocked_completes_two_step_workflow() -> Result<(), String> {
        let workflow = two_step_workflow(ConstValue::I64(42))?;
        let mut run = test_frame(&workflow)?;
        let mut store = ValueStore::new();

        let result = run_until_blocked(&workflow, &mut run, StepBudget::MAX, &mut store)
            .map_err(|e| e.to_string())?;

        ensure_equal(
            result,
            EngineSignal::Finished(SlotValue::I64(42), Taint::Clean),
        )?;
        ensure_equal(run.executed(), 2)
    }

    #[test]
    fn run_until_blocked_exhausts_zero_budget() -> Result<(), String> {
        let workflow = two_step_workflow(ConstValue::I64(1))?;
        let mut run = test_frame(&workflow)?;
        let mut store = ValueStore::new();

        let result = run_until_blocked(&workflow, &mut run, StepBudget::new(0), &mut store)
            .map_err(|e| e.to_string())?;

        ensure_equal(result, EngineSignal::StepBudgetExhausted)?;
        ensure_equal(run.executed(), 0)
    }

    #[test]
    fn drive_deterministic_with_one_budget_stops_after_first_step() -> Result<(), String> {
        let workflow = two_step_workflow(ConstValue::I64(7))?;
        let mut run = test_frame(&workflow)?;
        let mut store = ValueStore::new();
        let mut budget = StepBudget::new(1);

        let result = drive_deterministic(&workflow, &mut run, &mut budget, &mut store)
            .map_err(|e| e.to_string())?;

        ensure_equal(result, EngineSignal::StepBudgetExhausted)?;
        ensure_equal(run.executed(), 1)?;
        ensure_equal(run.pc(), StepIdx::new(1))
    }

    #[test]
    fn drive_deterministic_exact_budget_completes() -> Result<(), String> {
        let workflow = two_step_workflow(ConstValue::I64(33))?;
        let mut run = test_frame(&workflow)?;
        let mut store = ValueStore::new();
        let mut budget = StepBudget::new(2);

        let result = drive_deterministic(&workflow, &mut run, &mut budget, &mut store)
            .map_err(|e| e.to_string())?;

        ensure_equal(
            result,
            EngineSignal::Finished(SlotValue::I64(33), Taint::Clean),
        )?;
        ensure_equal(run.executed(), 2)
    }

    #[test]
    fn drive_deterministic_stops_on_do_node_suspension() -> Result<(), String> {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([crate::workflow::CompiledInputSlot {
                slot: SlotIdx::new(0),
                kind: crate::workflow::InputSlotKind::Any,
                constraint: crate::workflow::CompiledInputConstraint::required(),
            }]),
            name: Box::<str>::from("do_suspend"),
            digest: WorkflowDigest::from_bytes([0xDD; 32]),
            nodes: vec![
                node(
                    StepIdx::new(0),
                    CompiledNodeKind::Do {
                        action: crate::ids::ActionId::new(1),
                        input: SlotIdx::new(0),
                    },
                    Some(SlotIdx::new(0)),
                    Some(StepIdx::new(1)),
                ),
                node(
                    StepIdx::new(1),
                    CompiledNodeKind::Finish {
                        result: SlotIdx::ZERO,
                    },
                    None,
                    None,
                ),
            ]
            .into_boxed_slice(),
            expressions: Box::new([]),
            accessors: Box::new([]),
            constants: Box::new([]),
            slot_count: 1,
            symbols_count: 0,
            entry: StepIdx::new(0),
            resource_contract: crate::ResourceContract::DEFAULT,
            step_names: Box::new([]),
        })
        .map_err(|e| e.to_string())?;
        let mut run = test_frame(&workflow)?;
        let mut store = ValueStore::new();

        let mut budget = StepBudget::MAX;
        let result = drive_deterministic(&workflow, &mut run, &mut budget, &mut store)
            .map_err(|e| e.to_string())?;

        ensure_equal(result, EngineSignal::AwaitingAction)
    }

    #[test]
    fn drive_steps_replays_tlc_grants() -> Result<(), String> {
        // Compose Consume edges until the first refusal or the two-node Finish.
        let workflow = two_step_workflow(ConstValue::I64(42))?;
        let fixture = include_str!("../../tests/fixtures/drive_budget.txt");
        let mut traces = 0;
        for trace in fixture.lines().collect::<Vec<_>>().chunks_exact(4) {
            let Some(first) = trace.first() else {
                return Err("empty trace".into());
            };
            if !first.starts_with("Construct|") {
                continue;
            }
            let field = |n| {
                first
                    .split('|')
                    .nth(n)
                    .ok_or("missing budget field")?
                    .parse::<u64>()
                    .map_err(|_| "bad grant")
            };
            let mut budget = StepBudget::new(field(1)?);
            ensure_equal(budget.remaining(), field(3)?)?;
            let mut wrapped = test_frame(&workflow)?;
            let signal = run_until_blocked(
                &workflow,
                &mut wrapped,
                budget.clone(),
                &mut ValueStore::new(),
            )
            .map_err(|e| e.to_string())?;
            let mut run = test_frame(&workflow)?;
            let direct =
                drive_deterministic(&workflow, &mut run, &mut budget, &mut ValueStore::new())
                    .map_err(|e| e.to_string())?;
            ensure_equal(&signal, &direct)?;
            ensure_equal(&wrapped, &run)?;
            let mut used = 0;
            for row in trace.iter().take(2) {
                let columns = row.split('|').collect::<Vec<_>>();
                let &[_, _, _, _, grant, after] = columns.as_slice() else {
                    return Err(row.to_string());
                };
                if grant == "Taken" {
                    used += 1;
                }
                if grant == "Exhausted" || used == 2 {
                    ensure_equal(budget.remaining().to_string(), after.to_owned())?;
                    break;
                }
            }
            ensure_equal(run.executed(), used)?;
            ensure_equal(run.pc(), StepIdx::new(u16::from(used > 0)))?;
            ensure_equal(
                direct,
                if used == 2 {
                    EngineSignal::Finished(SlotValue::I64(42), Taint::Clean)
                } else {
                    EngineSignal::StepBudgetExhausted
                },
            )?;
            traces += 1;
        }
        ensure_equal(traces, 6)
    }
}
