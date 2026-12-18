#![forbid(unsafe_code)]

use crate::engine::drive::drive_deterministic_full;
use crate::engine::drive::tests::common::{cn, fin, nop, setc};
use crate::engine::types::{
    EvidenceCollector, EvidenceEvent, RetryPolicy, RuntimeEngineError, RuntimeSignal,
};
use crate::primitives::collect::CollectStates;
use vb_core::capability::CapabilitySet;
use vb_core::engine::StepBudget;
use vb_core::errors::CoreError;
use vb_core::frame::{RunFrame, StepState};
use vb_core::ids::{ConstIdx, ExprIdx, RunId, SlotIdx, StepIdx, SymbolId, WorkflowDigest};
use vb_core::value::{ConstValue, SlotValue, Taint};
use vb_core::value_store::{ObjectField, ValueStore};
use vb_core::workflow::{
    BranchContinuation, CompiledInputConstraint, CompiledInputSlot, CompiledNode, CompiledNodeKind,
    CompiledWorkflow, ExprBranch, ExprOp, ExprProgram, ResourceContract, SlotBranch, WorkflowParts,
};

const ROWS: &str = include_str!("../../../../tests/fixtures/scalar_drive.txt");

struct Replay {
    plan: CompiledWorkflow,
    run: RunFrame,
    store: ValueStore,
    budget: u64,
    evidence_capacity: usize,
}
type InitSlot = (u16, SlotValue, Taint);
type ReplayInputs = (
    Vec<CompiledNode>,
    u16,
    Vec<ConstValue>,
    Vec<ExprProgram>,
    u32,
    Vec<u16>,
    Vec<InitSlot>,
    u64,
    usize,
);

fn replay_case(case: &str) -> Result<Replay, String> {
    let (
        nodes,
        slot_count,
        constants,
        expressions,
        symbol_count,
        inputs,
        initial,
        budget,
        evidence_capacity,
    ): ReplayInputs = match case {
        "Nop" => (
            vec![nop(0, 1), fin(1, 0)],
            4,
            vec![],
            vec![],
            0,
            vec![0],
            vec![(0, SlotValue::I64(7), Taint::Clean)],
            1,
            32,
        ),
        "SetConst" => (
            vec![setc(0, 0, 0, 1), fin(1, 0)],
            4,
            vec![ConstValue::I64(42)],
            vec![],
            0,
            vec![],
            vec![],
            1,
            32,
        ),
        "Copy" => (
            vec![
                cn(
                    0,
                    Some(1),
                    Some(1),
                    CompiledNodeKind::Copy {
                        source: SlotIdx::new(0),
                    },
                ),
                fin(1, 1),
            ],
            4,
            vec![],
            vec![],
            0,
            vec![0],
            vec![(0, SlotValue::I64(99), Taint::Secret)],
            1,
            32,
        ),
        "CopyMissing" => (
            vec![
                cn(
                    0,
                    Some(1),
                    Some(1),
                    CompiledNodeKind::Copy {
                        source: SlotIdx::new(0),
                    },
                ),
                fin(1, 1),
            ],
            4,
            vec![],
            vec![],
            0,
            vec![0],
            vec![],
            1,
            32,
        ),
        "EvalExpr" | "DivideByZero" => {
            let (rhs, op) = if case == "DivideByZero" {
                (0, ExprOp::Div)
            } else {
                (31, ExprOp::Add)
            };
            let expr = ExprProgram::try_from_ops(Box::from([
                ExprOp::LoadConst(ConstIdx::new(0)),
                ExprOp::LoadConst(ConstIdx::new(1)),
                op,
            ]))
            .map_err(|error| format!("invalid replay expression: {error}"))?;
            (
                vec![
                    cn(
                        0,
                        Some(1),
                        Some(1),
                        CompiledNodeKind::EvalExpr {
                            expr: ExprIdx::new(0),
                        },
                    ),
                    fin(1, 1),
                ],
                4,
                vec![ConstValue::I64(11), ConstValue::I64(rhs)],
                vec![expr],
                0,
                vec![],
                vec![],
                1,
                32,
            )
        }
        "BuildObject" | "BuildObjectCapacity" | "BuildObjectCapacityExact" => (
            vec![
                cn(
                    0,
                    Some(2),
                    Some(1),
                    CompiledNodeKind::BuildObject {
                        fields: Box::from([(SymbolId::new(0), SlotIdx::new(0))]),
                    },
                ),
                fin(1, 2),
            ],
            4,
            vec![],
            vec![],
            1,
            vec![0],
            vec![(0, SlotValue::I64(11), Taint::Secret)],
            1,
            32,
        ),
        "BuildList" | "BuildListCapacity" | "BuildListCapacityExact" => (
            vec![
                cn(
                    0,
                    Some(2),
                    Some(1),
                    CompiledNodeKind::BuildList {
                        items: Box::from([SlotIdx::new(0), SlotIdx::new(1)]),
                    },
                ),
                fin(1, 2),
            ],
            4,
            vec![],
            vec![],
            0,
            vec![0, 1],
            vec![
                (0, SlotValue::I64(11), Taint::Secret),
                (1, SlotValue::I64(22), Taint::Clean),
            ],
            1,
            32,
        ),
        "ChooseTrue" | "ChooseFalse" | "ChooseBoth" | "ChooseOtherwise" | "ChooseNonBool" => {
            let condition = if case == "ChooseNonBool" {
                ExprOp::LoadSlot(SlotIdx::ZERO)
            } else {
                ExprOp::LoadConst(ConstIdx::new(0))
            };
            let first = ExprProgram::try_from_ops(Box::from([condition]))
                .map_err(|error| format!("invalid condition expression: {error}"))?;
            let second =
                ExprProgram::try_from_ops(Box::from([ExprOp::LoadConst(ConstIdx::new(1))]))
                    .map_err(|error| format!("invalid condition expression: {error}"))?;
            let a = ConstValue::Bool(matches!(case, "ChooseTrue" | "ChooseBoth"));
            let b = ConstValue::Bool(matches!(case, "ChooseFalse" | "ChooseBoth"));
            (
                vec![
                    cn(
                        0,
                        None,
                        None,
                        CompiledNodeKind::Choose {
                            branches: Box::from([
                                ExprBranch {
                                    condition: ExprIdx::new(0),
                                    target: StepIdx::new(1),
                                },
                                ExprBranch {
                                    condition: ExprIdx::new(1),
                                    target: StepIdx::new(2),
                                },
                            ]),
                            otherwise: BranchContinuation::Target(StepIdx::new(1)),
                        },
                    ),
                    fin(1, 0),
                    fin(2, 0),
                ],
                4,
                vec![a, b],
                vec![first, second],
                0,
                vec![0],
                vec![(0, SlotValue::I64(7), Taint::Clean)],
                1,
                32,
            )
        }
        "ChooseSlotTrue" | "ChooseSlotFalse" | "ChooseSlotMissing" | "ChooseSlotNonBool" => {
            let initial = match case {
                "ChooseSlotMissing" => vec![],
                "ChooseSlotNonBool" => vec![(0, SlotValue::I64(7), Taint::Clean)],
                _ => vec![(0, SlotValue::Bool(case == "ChooseSlotTrue"), Taint::Clean)],
            };
            (
                vec![
                    cn(
                        0,
                        None,
                        None,
                        CompiledNodeKind::ChooseSlot {
                            branches: Box::from([SlotBranch {
                                condition: SlotIdx::new(0),
                                target: StepIdx::new(1),
                            }]),
                            otherwise: BranchContinuation::Target(StepIdx::new(2)),
                        },
                    ),
                    fin(1, 0),
                    fin(2, 0),
                ],
                4,
                vec![],
                vec![],
                0,
                vec![0],
                initial,
                1,
                32,
            )
        }
        "Jump" => (
            vec![
                cn(
                    0,
                    None,
                    None,
                    CompiledNodeKind::Jump {
                        target: StepIdx::new(1),
                    },
                ),
                fin(1, 0),
            ],
            4,
            vec![],
            vec![],
            0,
            vec![0],
            vec![(0, SlotValue::I64(7), Taint::Clean)],
            1,
            32,
        ),
        "FinishMissing" => (
            vec![fin(0, 0)],
            4,
            vec![],
            vec![],
            0,
            vec![0],
            vec![],
            1,
            32,
        ),
        "Finish" => (
            vec![fin(0, 0)],
            4,
            vec![],
            vec![],
            0,
            vec![0],
            vec![(0, SlotValue::Bool(true), Taint::Clean)],
            1,
            32,
        ),
        "BudgetZero" => (
            vec![nop(0, 1), fin(1, 0)],
            4,
            vec![],
            vec![],
            0,
            vec![0],
            vec![(0, SlotValue::I64(7), Taint::Clean)],
            0,
            32,
        ),
        "BudgetExact" => (
            vec![nop(0, 1), fin(1, 0)],
            4,
            vec![],
            vec![],
            0,
            vec![0],
            vec![(0, SlotValue::I64(7), Taint::Clean)],
            1,
            32,
        ),
        "EvidenceZero" | "EvidenceCapacity" | "EvidenceCapacityBelow" | "EvidenceCapacityExact" => {
            let capacity = match case {
                "EvidenceZero" => 0,
                "EvidenceCapacity" => 1,
                "EvidenceCapacityBelow" => 2,
                _ => 3,
            };
            (
                vec![setc(0, 0, 0, 1), fin(1, 0)],
                4,
                vec![ConstValue::I64(42)],
                vec![],
                0,
                vec![],
                vec![],
                1,
                capacity,
            )
        }
        _ => return Err(format!("unknown ScalarDrive case: {case}")),
    };
    let step_names: Box<[Box<str>]> = (0..nodes.len())
        .map(|index| format!("s{index}").into_boxed_str())
        .collect();
    let input_slots: Box<[CompiledInputSlot]> = inputs
        .into_iter()
        .map(|slot| CompiledInputSlot {
            slot: SlotIdx::new(slot),
            kind: vb_core::workflow::InputSlotKind::Any,
            constraint: CompiledInputConstraint::required(),
        })
        .collect();
    let plan = CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: "ScalarDriveReplay".into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        nodes: nodes.into_boxed_slice(),
        expressions: expressions.into_boxed_slice(),
        accessors: Box::from([]),
        constants: constants.into_boxed_slice(),
        slot_count,
        symbols_count: symbol_count,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names,
        input_slots,
    })
    .map_err(|error| format!("invalid {case} replay workflow: {error}"))?;
    let mut run = RunFrame::new(
        RunId::new(130),
        StepIdx::new(0),
        plan.node_count(),
        slot_count,
    )
    .map_err(|error| format!("frame creation failed: {error}"))?;
    for (slot, value, taint) in initial {
        run.write_slot_with_taint(SlotIdx::new(slot), value, taint)
            .map_err(|error| format!("input initialization failed: {error}"))?;
    }
    let cap_store = matches!(
        case,
        "BuildListCapacity"
            | "BuildListCapacityExact"
            | "BuildObjectCapacity"
            | "BuildObjectCapacityExact"
    );
    let arena_limit = match case {
        "BuildListCapacity" => 1,
        "BuildObjectCapacity" => 1,
        "BuildListCapacityExact" => 2,
        "BuildObjectCapacityExact" => 3,
        _ => 0,
    };
    let mut store = if cap_store {
        ValueStore::with_max_slots(arena_limit)
    } else {
        ValueStore::new()
    };
    if cap_store {
        if case.starts_with("BuildObjectCapacity") {
            store
                .insert_symbol("key")
                .map_err(|error| format!("arena boundary setup failed: {error}"))?;
            if case == "BuildObjectCapacityExact" {
                store
                    .insert_list(Box::from([]))
                    .map_err(|error| format!("arena boundary setup failed: {error}"))?;
            }
        } else {
            store
                .insert_list(Box::from([]))
                .map_err(|error| format!("arena boundary setup failed: {error}"))?;
        }
    }
    if case == "BuildObject" {
        let inserted = store
            .insert_symbol("key")
            .map_err(|error| format!("object key setup failed: {error}"))?;
        if inserted != SymbolId::new(0) {
            return Err("unexpected object symbol index".into());
        }
    }
    Ok(Replay {
        plan,
        run,
        store,
        budget,
        evidence_capacity,
    })
}

fn kind_name(kind: &CompiledNodeKind) -> &'static str {
    match kind {
        CompiledNodeKind::Nop => "Nop",
        CompiledNodeKind::SetConst { .. } => "SetConst",
        CompiledNodeKind::Copy { .. } => "Copy",
        CompiledNodeKind::EvalExpr { .. } => "EvalExpr",
        CompiledNodeKind::BuildObject { .. } => "BuildObject",
        CompiledNodeKind::BuildList { .. } => "BuildList",
        CompiledNodeKind::Choose { .. } => "Choose",
        CompiledNodeKind::ChooseSlot { .. } => "ChooseSlot",
        CompiledNodeKind::Jump { .. } => "Jump",
        CompiledNodeKind::Finish { .. } => "Finish",
        _ => "Other",
    }
}
fn value_code(value: SlotValue) -> String {
    match value {
        SlotValue::Null => "null".into(),
        SlotValue::Bool(value) => value.to_string(),
        SlotValue::I64(value) => value.to_string(),
        SlotValue::F64(value) => value.to_string(),
        SlotValue::Symbol(value) => format!("sym{}", value.get()),
        SlotValue::List(id) => format!("L{}", id.get()),
        SlotValue::Object(id) => format!("O{}", id.get()),
        SlotValue::Blob(id) => format!("B{}", id.get()),
        other => format!("unsupported:{other:?}"),
    }
}
pub(super) fn slots_code(run: &RunFrame) -> String {
    run.slots_snapshot()
        .into_iter()
        .map(|value| value.map_or_else(|| "-".into(), value_code))
        .collect::<Vec<_>>()
        .join(";")
}
fn taint_code(taint: Taint) -> &'static str {
    match taint {
        Taint::Clean => "C",
        Taint::Secret => "S",
        Taint::DerivedFromSecret => "D",
        Taint::Random => "R",
        Taint::TimeDependent => "T",
        _ => "?",
    }
}
pub(super) fn taints_code(run: &RunFrame) -> String {
    let slots = run.slots_snapshot();
    run.taint_snapshot()
        .into_iter()
        .enumerate()
        .map(|(index, taint)| {
            if slots.get(index).is_some_and(Option::is_none) {
                "-"
            } else {
                taint_code(taint)
            }
        })
        .collect::<Vec<_>>()
        .join(";")
}
pub(super) fn state_code(run: &RunFrame) -> String {
    let mut states = run
        .states_snapshot()
        .into_iter()
        .map(|state| match state {
            StepState::Pending => "P",
            StepState::Running => "R",
            StepState::Succeeded => "S",
            StepState::Failed => "F",
            StepState::Skipped => "K",
            StepState::Waiting => "W",
            StepState::Asking => "A",
            StepState::Cancelled => "C",
            _ => "?",
        })
        .collect::<Vec<_>>();
    while states.len() < 3 {
        states.push("-");
    }
    states.join("")
}
pub(super) fn evidence_code(events: &[EvidenceEvent]) -> Result<String, String> {
    events
        .iter()
        .map(|event| match event {
            EvidenceEvent::StepStarted { step } => Ok(format!("B{}", step.get())),
            EvidenceEvent::StepFailed { step } => Ok(format!("F{}", step.get())),
            EvidenceEvent::StepSucceeded { step, output } => Ok(format!(
                "Y{}:{}",
                step.get(),
                output.map_or_else(|| "-".into(), |slot| slot.get().to_string())
            )),
            EvidenceEvent::SlotWritten {
                slot,
                value,
                taint,
                extra,
            } => {
                if extra.is_some() {
                    return Err("unexpected scalar evidence extra".into());
                }
                Ok(format!(
                    "W{}={}@{}",
                    slot.get(),
                    value_code(*value),
                    taint_code(*taint)
                ))
            }
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|events| {
            if events.is_empty() {
                "-".into()
            } else {
                events.join(",")
            }
        })
}
fn payload_code(run: &RunFrame, store: &ValueStore, slot: u16) -> Result<String, String> {
    let Ok(value) = run.read_slot(SlotIdx::new(slot)) else {
        return Ok("-".into());
    };
    match *value {
        SlotValue::List(id) => store
            .list_items_with_taint(id)
            .map_err(|error| format!("list handle did not resolve: {error}"))?
            .map(|(value, taint)| Ok(format!("{}@{}", value_code(value), taint_code(taint))))
            .collect::<Result<Vec<_>, String>>()
            .map(|items| format!("L[{}]", items.join(","))),
        SlotValue::Object(id) => store
            .object(id)
            .map_err(|error| format!("object handle did not resolve: {error}"))?
            .iter()
            .map(|field: &ObjectField| {
                let key = store
                    .symbol(field.key)
                    .map_err(|error| format!("object key did not resolve: {error}"))?;
                Ok(format!(
                    "{}@{}={value}",
                    key,
                    taint_code(field.taint),
                    value = value_code(field.value)
                ))
            })
            .collect::<Result<Vec<_>, String>>()
            .map(|fields| format!("O[{}]", fields.join(","))),
        _ => Ok("-".into()),
    }
}
fn replay_edge(
    replay: &mut Replay,
    evidence: &mut EvidenceCollector,
    case: &str,
    units: u64,
    expected: &str,
) -> Result<(), String> {
    let entry = replay
        .plan
        .node(replay.run.pc())
        .ok_or("missing entry node")?;
    let kind = kind_name(&entry.kind);
    let mut budget = StepBudget::new(units);
    let outcome = drive_deterministic_full(
        &replay.plan,
        &mut replay.run,
        &mut budget,
        &mut replay.store,
        &[],
        RetryPolicy::NEVER,
        evidence,
        &mut CollectStates::new(),
        &CapabilitySet::empty(),
        1,
    );
    let signal = match outcome {
        Err(RuntimeEngineError::Core(CoreError::SlotUninitialized {
            slot: SlotIdx::ZERO,
        })) => "MissingSlot0",
        Err(RuntimeEngineError::Core(CoreError::TypeMismatch {
            expected: "boolean",
            found: "number",
        })) => "NonBoolean",
        Err(RuntimeEngineError::Core(CoreError::DivisionByZero)) => "DivisionByZero",
        Err(RuntimeEngineError::Core(CoreError::BudgetExceeded {
            budget: "max_slots",
            limit: 1,
        })) => "ArenaFull",
        Err(RuntimeEngineError::Core(CoreError::EvidenceCapacityExceeded {
            step: StepIdx::ZERO,
            slot: SlotIdx::ZERO,
            capacity,
            len,
            required,
        })) if capacity == replay.evidence_capacity && len == capacity => {
            match (capacity, required) {
                (0, "evidence StepStarted event") => "StartFull",
                (1, "evidence SlotWritten event") => "WriteFull",
                (2, "evidence StepSucceeded event") => "SuccessFull",
                _ => {
                    return Err(format!(
                        "unexpected evidence refusal: {capacity} {required}"
                    ));
                }
            }
        }
        Ok(RuntimeSignal::Finished(SlotValue::Bool(true))) if case == "Finish" => "Finished",
        Ok(RuntimeSignal::Finished(SlotValue::I64(7))) if case == "BudgetExact" => "Finished",
        Ok(RuntimeSignal::StepBudgetExhausted) => "StepBudgetExhausted",
        result => return Err(format!("unexpected {case} drive outcome: {result:?}")),
    };
    let payload = entry.output.slot().map_or_else(
        || Ok("-".into()),
        |slot| payload_code(&replay.run, &replay.store, slot.get()),
    )?;
    let events = evidence.drain();
    let row = format!(
        "{kind}|{case}|{}|{}|{}|{signal}|{}|{}|{}|{}|{payload}",
        replay.run.pc().get(),
        replay.run.executed(),
        budget.remaining(),
        state_code(&replay.run),
        slots_code(&replay.run),
        taints_code(&replay.run),
        evidence_code(&events)?
    );
    if row != expected {
        return Err(format!("scalar replay got {row}, expected {expected}"));
    }
    Ok(())
}

#[test]
fn scalar_drive_replays_tlc_edges() -> Result<(), String> {
    let mut rows = std::collections::BTreeMap::new();
    for row in ROWS.lines() {
        let case = row.split('|').nth(1).ok_or("missing scalar case")?;
        if rows.insert(case, row).is_some() {
            return Err(format!("duplicate scalar case {case}"));
        }
    }
    let expected = [
        "BudgetExact",
        "BudgetPrefix",
        "BudgetZero",
        "BuildList",
        "BuildListCapacity",
        "BuildListCapacityExact",
        "BuildObject",
        "BuildObjectCapacity",
        "BuildObjectCapacityExact",
        "ChooseBoth",
        "ChooseFalse",
        "ChooseNonBool",
        "ChooseOtherwise",
        "ChooseSlotFalse",
        "ChooseSlotMissing",
        "ChooseSlotNonBool",
        "ChooseSlotTrue",
        "ChooseTrue",
        "Copy",
        "CopyMissing",
        "DivideByZero",
        "EvalExpr",
        "EvidenceCapacity",
        "EvidenceCapacityBelow",
        "EvidenceCapacityExact",
        "EvidenceZero",
        "Finish",
        "FinishMissing",
        "Jump",
        "Nop",
        "SetConst",
    ];
    if !rows.keys().copied().eq(expected) {
        return Err(format!("unexpected scalar cases: {:?}", rows.keys()));
    }
    let mut exact = replay_case("BudgetExact")?;
    let mut evidence = EvidenceCollector::with_capacity(exact.evidence_capacity);
    for case in ["BudgetPrefix", "BudgetExact"] {
        let row = rows.remove(case).ok_or("missing prefix")?;
        replay_edge(&mut exact, &mut evidence, case, 1, row)?;
    }
    for (case, row) in rows {
        let mut replay = replay_case(case)?;
        let mut evidence = EvidenceCollector::with_capacity(replay.evidence_capacity);
        let units = replay.budget;
        replay_edge(&mut replay, &mut evidence, case, units, row)?;
    }
    Ok(())
}
