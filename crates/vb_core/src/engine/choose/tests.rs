use super::*;
use crate::errors::EngineError;
use crate::ids::{ExprIdx, RunId, SlotIdx, StepIdx};
use crate::value::SlotValue;
use crate::workflow::{ExprBranch, SlotBranch, node};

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

fn test_frame(slot_count: u16) -> Result<crate::frame::RunFrame, String> {
    crate::frame::RunFrame::new(RunId::new(1), StepIdx::new(0), 10, slot_count)
        .map_err(|e| e.to_string())
}

#[test]
fn choose_slot_takes_first_matching_branch() -> Result<(), String> {
    let mut run = test_frame(3)?;
    run.write_slot(SlotIdx::new(0), SlotValue::Bool(true))
        .map_err(|e| e.to_string())?;
    run.write_slot(SlotIdx::new(1), SlotValue::Bool(true))
        .map_err(|e| e.to_string())?;

    let branches = vec![
        SlotBranch {
            condition: SlotIdx::new(0),
            target: StepIdx::new(5),
        },
        SlotBranch {
            condition: SlotIdx::new(1),
            target: StepIdx::new(7),
        },
    ];
    let result = choose_slot_branch(&mut run, &branches, Some(StepIdx::new(9)))
        .map_err(|e| e.to_string())?;

    ensure_equal(result, crate::EngineSignal::Continue)?;
    ensure_equal(run.pc(), StepIdx::new(5))
}

#[test]
fn choose_slot_skips_false_takes_second_branch() -> Result<(), String> {
    let mut run = test_frame(3)?;
    run.write_slot(SlotIdx::new(0), SlotValue::Bool(false))
        .map_err(|e| e.to_string())?;
    run.write_slot(SlotIdx::new(1), SlotValue::Bool(true))
        .map_err(|e| e.to_string())?;

    let branches = vec![
        SlotBranch {
            condition: SlotIdx::new(0),
            target: StepIdx::new(5),
        },
        SlotBranch {
            condition: SlotIdx::new(1),
            target: StepIdx::new(7),
        },
    ];
    let result = choose_slot_branch(&mut run, &branches, Some(StepIdx::new(9)))
        .map_err(|e| e.to_string())?;

    ensure_equal(result, crate::EngineSignal::Continue)?;
    ensure_equal(run.pc(), StepIdx::new(7))
}

#[test]
fn choose_slot_takes_otherwise_when_all_false() -> Result<(), String> {
    let mut run = test_frame(2)?;
    run.write_slot(SlotIdx::new(0), SlotValue::Bool(false))
        .map_err(|e| e.to_string())?;
    run.write_slot(SlotIdx::new(1), SlotValue::Bool(false))
        .map_err(|e| e.to_string())?;

    let branches = vec![
        SlotBranch {
            condition: SlotIdx::new(0),
            target: StepIdx::new(5),
        },
        SlotBranch {
            condition: SlotIdx::new(1),
            target: StepIdx::new(7),
        },
    ];
    let _result = choose_slot_branch(&mut run, &branches, Some(StepIdx::new(3)))
        .map_err(|e| e.to_string())?;

    ensure_equal(run.pc(), StepIdx::new(3))
}

#[test]
fn choose_slot_without_otherwise_returns_error() -> Result<(), String> {
    let mut run = test_frame(1)?;
    run.write_slot(SlotIdx::new(0), SlotValue::Bool(false))
        .map_err(|e| e.to_string())?;

    let branches = vec![SlotBranch {
        condition: SlotIdx::new(0),
        target: StepIdx::new(5),
    }];
    let result = choose_slot_branch(&mut run, &branches, None);

    match result {
        Err(EngineError::MissingNextStep { step: _ }) => Ok(()),
        other => Err(format!("unexpected result: {other:?}")),
    }
}

#[test]
fn choose_slot_rejects_non_bool_condition() -> Result<(), String> {
    let mut run = test_frame(1)?;
    run.write_slot(SlotIdx::new(0), SlotValue::I64(1))
        .map_err(|e| e.to_string())?;

    let branches = vec![SlotBranch {
        condition: SlotIdx::new(0),
        target: StepIdx::new(5),
    }];
    let result = choose_slot_branch(&mut run, &branches, Some(StepIdx::new(3)));

    match result {
        Err(EngineError::TypeMismatch {
            expected: "boolean",
            found: "number",
        }) => Ok(()),
        other => Err(format!("unexpected result: {other:?}")),
    }
}

#[test]
fn choose_slot_empty_branches_takes_otherwise() -> Result<(), String> {
    let mut run = test_frame(1)?;
    let branches: Vec<SlotBranch> = vec![];
    let _result = choose_slot_branch(&mut run, &branches, Some(StepIdx::new(2)))
        .map_err(|e| e.to_string())?;

    ensure_equal(run.pc(), StepIdx::new(2))
}

fn minimal_expr_plan() -> Result<crate::workflow::CompiledWorkflow, String> {
    use crate::ids::{ConstIdx, ExprIdx, WorkflowDigest};
    use crate::value::ConstValue;
    use crate::workflow::{CompiledNodeKind, CompiledWorkflow, ExprOp, ExprProgram, WorkflowParts};

    let expr_true =
        ExprProgram::try_from_ops(vec![ExprOp::LoadConst(ConstIdx::new(0))].into_boxed_slice())
            .map_err(crate::WorkflowError::Expression)
            .map_err(|e| e.to_string())?;
    let expr_false =
        ExprProgram::try_from_ops(vec![ExprOp::LoadConst(ConstIdx::new(1))].into_boxed_slice())
            .map_err(crate::WorkflowError::Expression)
            .map_err(|e| e.to_string())?;

    let result = SlotIdx::new(0);
    let finish = StepIdx::new(4);
    let branch = |step, constant| {
        node(
            StepIdx::new(step),
            CompiledNodeKind::SetConst {
                value: ConstIdx::new(constant),
            },
            Some(result),
            Some(finish),
        )
    };
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::<str>::from("choose_expr_test"),
        digest: WorkflowDigest::from_bytes([0x55; 32]),
        nodes: vec![
            node(
                StepIdx::new(0),
                CompiledNodeKind::Choose {
                    branches: vec![
                        ExprBranch {
                            condition: ExprIdx::new(0),
                            target: StepIdx::new(1),
                        },
                        ExprBranch {
                            condition: ExprIdx::new(1),
                            target: StepIdx::new(2),
                        },
                    ]
                    .into_boxed_slice(),
                    otherwise: Some(StepIdx::new(3)).into(),
                },
                None,
                None,
            ),
            branch(1, 0),
            branch(2, 1),
            branch(3, 1),
            node(finish, CompiledNodeKind::Finish { result }, None, None),
        ]
        .into_boxed_slice(),
        expressions: vec![expr_true, expr_false].into_boxed_slice(),
        accessors: Box::new([]),
        constants: vec![ConstValue::Bool(true), ConstValue::Bool(false)].into_boxed_slice(),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: crate::ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })
    .map_err(|e| e.to_string())
}

#[test]
fn choose_expr_takes_first_true_branch() -> Result<(), String> {
    let plan = minimal_expr_plan()?;
    let mut run = test_frame(1)?;
    let mut store = crate::ValueStore::new();

    let branches = vec![
        ExprBranch {
            condition: crate::ids::ExprIdx::new(0),
            target: StepIdx::new(1),
        },
        ExprBranch {
            condition: crate::ids::ExprIdx::new(1),
            target: StepIdx::new(2),
        },
    ];
    let result = choose_expr_branch(
        &plan,
        &mut run,
        &mut store,
        &branches,
        Some(StepIdx::new(3)),
    )
    .map_err(|e| e.to_string())?;

    ensure_equal(result, crate::EngineSignal::Continue)?;
    ensure_equal(run.pc(), StepIdx::new(1))
}

#[test]
fn choose_expr_takes_otherwise_when_all_false() -> Result<(), String> {
    let plan = minimal_expr_plan()?;
    let mut run = test_frame(1)?;
    let mut store = crate::ValueStore::new();

    let branches = vec![ExprBranch {
        condition: crate::ids::ExprIdx::new(1),
        target: StepIdx::new(2),
    }];
    let _result = choose_expr_branch(
        &plan,
        &mut run,
        &mut store,
        &branches,
        Some(StepIdx::new(3)),
    )
    .map_err(|e| e.to_string())?;

    ensure_equal(run.pc(), StepIdx::new(3))
}

fn slot_condition_plan() -> Result<crate::workflow::CompiledWorkflow, String> {
    use crate::ids::WorkflowDigest;
    use crate::workflow::{CompiledNodeKind, CompiledWorkflow, ExprOp, ExprProgram, WorkflowParts};

    let condition_slot_zero =
        ExprProgram::try_from_ops(vec![ExprOp::LoadSlot(SlotIdx::new(0))].into_boxed_slice())
            .map_err(crate::WorkflowError::Expression)
            .map_err(|e| e.to_string())?;
    let condition_slot_one =
        ExprProgram::try_from_ops(vec![ExprOp::LoadSlot(SlotIdx::new(1))].into_boxed_slice())
            .map_err(crate::WorkflowError::Expression)
            .map_err(|e| e.to_string())?;

    Ok(CompiledWorkflow::from_parts_unchecked(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::<str>::from("choose_parity_test"),
        digest: WorkflowDigest::from_bytes([0x66; 32]),
        nodes: vec![
            node(
                StepIdx::new(0),
                CompiledNodeKind::Choose {
                    branches: vec![
                        ExprBranch {
                            condition: ExprIdx::new(0),
                            target: StepIdx::new(1),
                        },
                        ExprBranch {
                            condition: ExprIdx::new(1),
                            target: StepIdx::new(2),
                        },
                    ]
                    .into_boxed_slice(),
                    otherwise: Some(StepIdx::new(3)).into(),
                },
                None,
                None,
            ),
            node(StepIdx::new(1), CompiledNodeKind::Nop, None, None),
            node(StepIdx::new(2), CompiledNodeKind::Nop, None, None),
            node(StepIdx::new(3), CompiledNodeKind::Nop, None, None),
        ]
        .into_boxed_slice(),
        expressions: vec![condition_slot_zero, condition_slot_one].into_boxed_slice(),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: crate::ResourceContract::DEFAULT,
        step_names: Box::new([]),
    }))
}

fn bool_conditions(first: bool, second: bool) -> Vec<(SlotIdx, SlotValue)> {
    vec![
        (SlotIdx::new(0), SlotValue::Bool(first)),
        (SlotIdx::new(1), SlotValue::Bool(second)),
    ]
}

fn assert_choose_parity(
    conditions: &[(SlotIdx, SlotValue)],
    otherwise: Option<StepIdx>,
    expected_pc: StepIdx,
    expected_result: Result<crate::EngineSignal, EngineError>,
) -> Result<(), String> {
    let plan = slot_condition_plan()?;
    let expr_branches = [
        ExprBranch {
            condition: ExprIdx::new(0),
            target: StepIdx::new(1),
        },
        ExprBranch {
            condition: ExprIdx::new(1),
            target: StepIdx::new(2),
        },
    ];
    let slot_branches = [
        SlotBranch {
            condition: SlotIdx::new(0),
            target: StepIdx::new(1),
        },
        SlotBranch {
            condition: SlotIdx::new(1),
            target: StepIdx::new(2),
        },
    ];
    let mut expr_run = test_frame(2)?;
    let mut slot_run = test_frame(2)?;
    for (slot, value) in conditions {
        expr_run
            .write_slot(*slot, *value)
            .map_err(|e| e.to_string())?;
        slot_run
            .write_slot(*slot, *value)
            .map_err(|e| e.to_string())?;
    }

    let mut store = crate::ValueStore::new();
    let expr_result =
        choose_expr_branch(&plan, &mut expr_run, &mut store, &expr_branches, otherwise);
    let slot_result = choose_slot_branch(&mut slot_run, &slot_branches, otherwise);
    let expected = expected_result.clone();
    ensure_equal(expr_result, expected)?;
    ensure_equal(slot_result, expected_result)?;
    ensure_equal(expr_run.pc(), expected_pc)?;
    ensure_equal(slot_run.pc(), expected_pc)
}

#[test]
fn choose_parity_first_match_identical() -> Result<(), String> {
    assert_choose_parity(
        &bool_conditions(true, true),
        Some(StepIdx::new(3)),
        StepIdx::new(1),
        Ok(crate::EngineSignal::Continue),
    )
}

#[test]
fn choose_parity_second_match_identical() -> Result<(), String> {
    assert_choose_parity(
        &bool_conditions(false, true),
        Some(StepIdx::new(3)),
        StepIdx::new(2),
        Ok(crate::EngineSignal::Continue),
    )
}

#[test]
fn choose_parity_fallback_identical() -> Result<(), String> {
    assert_choose_parity(
        &bool_conditions(false, false),
        Some(StepIdx::new(3)),
        StepIdx::new(3),
        Ok(crate::EngineSignal::Continue),
    )
}

#[test]
fn choose_parity_error_paths_identical() -> Result<(), String> {
    assert_choose_parity(
        &bool_conditions(false, false),
        None,
        StepIdx::new(0),
        Err(EngineError::MissingNextStep {
            step: StepIdx::new(0),
        }),
    )?;
    assert_choose_parity(
        &[(SlotIdx::new(0), SlotValue::I64(1))],
        Some(StepIdx::new(3)),
        StepIdx::new(0),
        Err(EngineError::TypeMismatch {
            expected: "boolean",
            found: "number",
        }),
    )
}
