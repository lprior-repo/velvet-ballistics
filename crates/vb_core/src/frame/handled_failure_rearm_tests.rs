use super::{RunFrame, StepState};
use crate::errors::CoreError;
use crate::ids::{FanoutLimit, RunId, SlotIdx, StepIdx, WorkflowDigest};
use crate::workflow::{
    CompiledInputConstraint, CompiledInputSlot, CompiledNode, CompiledNodeKind, CompiledWorkflow,
    ErrorRouting, InputSlotKind, ResourceContract, WorkflowParts, node,
};

const START: StepIdx = StepIdx::new(0);
const BODY: StepIdx = StepIdx::new(1);
const H2: StepIdx = StepIdx::new(2);
const H3: StepIdx = StepIdx::new(3);
const CONTROL: StepIdx = StepIdx::new(4);
const DONE: StepIdx = StepIdx::new(5);
const SLOT_COUNT: u16 = 4;
const REARM_ERROR: &str = "handled failure lacks successful owned recovery";

fn plan(handlers: &[(u16, u16)]) -> Result<CompiledWorkflow, String> {
    let mut nodes: Vec<CompiledNode> = vec![
        node(
            START,
            CompiledNodeKind::ForEachStart {
                input: SlotIdx::new(0),
                item_slot: SlotIdx::new(2),
                limit: FanoutLimit::new(2),
                body: BODY,
                done: DONE,
            },
            Some(SlotIdx::new(1)),
            None,
        ),
        node(BODY, CompiledNodeKind::Nop, None, Some(H2)),
        node(H2, CompiledNodeKind::Nop, None, Some(H3)),
        node(H3, CompiledNodeKind::Nop, None, Some(CONTROL)),
        node(
            CONTROL,
            CompiledNodeKind::ForEachNext {
                iterator_slot: SlotIdx::new(1),
                body: BODY,
                done: DONE,
            },
            Some(SlotIdx::new(2)),
            None,
        ),
        node(
            DONE,
            CompiledNodeKind::Finish {
                result: SlotIdx::new(0),
            },
            None,
            None,
        ),
    ];
    for (id, handler) in handlers {
        nodes
            .get_mut(usize::from(*id))
            .ok_or("handler target node missing")?
            .routing
            .error = ErrorRouting::Handler {
            handler: StepIdx::new(*handler),
            error_slot: None,
        };
    }
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([CompiledInputSlot {
            slot: SlotIdx::new(0),
            kind: InputSlotKind::Any,
            constraint: CompiledInputConstraint::required(),
        }]),
        name: Box::<str>::from("handled_failure_rearm"),
        digest: WorkflowDigest::from_bytes([0x33; 32]),
        nodes: nodes.into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count: SLOT_COUNT,
        symbols_count: 0,
        entry: START,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })
    .map_err(|e| e.to_string())
}

fn frame_with(
    plan: &CompiledWorkflow,
    states: &[(u16, StepState)],
    pc: u16,
) -> Result<RunFrame, String> {
    let mut frame = RunFrame::new(
        RunId::new(1),
        plan.entry(),
        plan.node_count(),
        plan.slot_count(),
    )
    .map_err(|e| e.to_string())?;
    for (id, state) in states {
        match *state {
            StepState::Pending => {}
            StepState::Succeeded => frame
                .mark_succeeded(StepIdx::new(*id))
                .map_err(|e| e.to_string())?,
            StepState::Failed => frame
                .mark_failed(StepIdx::new(*id))
                .map_err(|e| e.to_string())?,
            StepState::Running => frame
                .mark_running(StepIdx::new(*id))
                .map_err(|e| e.to_string())?,
            other => return Err(format!("unsupported test state: {other:?}")),
        }
    }
    frame.set_pc(StepIdx::new(pc)).map_err(|e| e.to_string())?;
    Ok(frame)
}

#[test]
fn accepted_owned_handler_chain_rearms_failed_step_to_pending() -> Result<(), String> {
    let wf = plan(&[(1, 2)])?;
    let mut frame = frame_with(
        &wf,
        &[
            (0, StepState::Succeeded),
            (1, StepState::Failed),
            (2, StepState::Succeeded),
            (4, StepState::Succeeded),
        ],
        1,
    )?;
    let pc_before = frame.pc();
    check_assert_eq!(
        frame.validate_handled_failure_rearm(&wf, CONTROL, BODY),
        Ok(())
    );
    check_assert_eq!(frame.rearm_handled_failure(&wf, CONTROL, BODY), Ok(()));
    check_assert_eq!(frame.step_state(BODY), Ok(StepState::Pending));
    check_assert_eq!(frame.step_state(START), Ok(StepState::Succeeded));
    check_assert_eq!(frame.step_state(H2), Ok(StepState::Succeeded));
    check_assert_eq!(frame.step_state(CONTROL), Ok(StepState::Succeeded));
    check_assert_eq!(frame.pc(), pc_before);
    Ok(())
}

#[test]
fn accepted_chained_handler_rearms_only_failed_step() -> Result<(), String> {
    let wf = plan(&[(1, 2), (2, 3)])?;
    let mut frame = frame_with(
        &wf,
        &[
            (0, StepState::Succeeded),
            (1, StepState::Failed),
            (2, StepState::Failed),
            (3, StepState::Succeeded),
            (4, StepState::Succeeded),
        ],
        1,
    )?;
    check_assert_eq!(frame.rearm_handled_failure(&wf, CONTROL, BODY), Ok(()));
    check_assert_eq!(frame.step_state(BODY), Ok(StepState::Pending));
    check_assert_eq!(frame.step_state(H2), Ok(StepState::Failed));
    check_assert_eq!(frame.step_state(H3), Ok(StepState::Succeeded));
    check_assert_eq!(frame.step_state(START), Ok(StepState::Succeeded));
    check_assert_eq!(frame.step_state(CONTROL), Ok(StepState::Succeeded));
    Ok(())
}

#[test]
fn rejected_pc_not_region_body_leaves_frame_unchanged() -> Result<(), String> {
    let wf = plan(&[(1, 2)])?;
    let mut frame = frame_with(
        &wf,
        &[
            (0, StepState::Succeeded),
            (1, StepState::Failed),
            (2, StepState::Succeeded),
            (4, StepState::Succeeded),
        ],
        2,
    )?;
    let before = frame.clone();
    check_assert_eq!(
        frame.rearm_handled_failure(&wf, CONTROL, BODY),
        Err(CoreError::InvalidCompiledWorkflow {
            reason: REARM_ERROR
        })
    );
    check_assert_eq!(frame, before);
    Ok(())
}

#[test]
fn rejected_region_start_not_succeeded_leaves_frame_unchanged() -> Result<(), String> {
    let wf = plan(&[(1, 2)])?;
    let mut frame = frame_with(
        &wf,
        &[
            (1, StepState::Failed),
            (2, StepState::Succeeded),
            (4, StepState::Succeeded),
        ],
        1,
    )?;
    let before = frame.clone();
    check_assert_eq!(
        frame.rearm_handled_failure(&wf, CONTROL, BODY),
        Err(CoreError::InvalidCompiledWorkflow {
            reason: REARM_ERROR
        })
    );
    check_assert_eq!(frame, before);
    Ok(())
}

#[test]
fn rejected_control_not_succeeded_leaves_frame_unchanged() -> Result<(), String> {
    let wf = plan(&[(1, 2)])?;
    let mut frame = frame_with(
        &wf,
        &[
            (0, StepState::Succeeded),
            (1, StepState::Failed),
            (2, StepState::Succeeded),
        ],
        1,
    )?;
    let before = frame.clone();
    check_assert_eq!(
        frame.rearm_handled_failure(&wf, CONTROL, BODY),
        Err(CoreError::InvalidCompiledWorkflow {
            reason: REARM_ERROR
        })
    );
    check_assert_eq!(frame, before);
    Ok(())
}

#[test]
fn rejected_failed_below_region_body_leaves_frame_unchanged() -> Result<(), String> {
    let wf = plan(&[(1, 2)])?;
    let mut frame = frame_with(
        &wf,
        &[(0, StepState::Succeeded), (4, StepState::Succeeded)],
        1,
    )?;
    let before = frame.clone();
    check_assert_eq!(
        frame.rearm_handled_failure(&wf, CONTROL, START),
        Err(CoreError::InvalidCompiledWorkflow {
            reason: REARM_ERROR
        })
    );
    check_assert_eq!(frame, before);
    Ok(())
}

#[test]
fn rejected_failed_at_or_above_control_leaves_frame_unchanged() -> Result<(), String> {
    let wf = plan(&[])?;
    for failed in [CONTROL, DONE] {
        let mut frame = frame_with(
            &wf,
            &[(0, StepState::Succeeded), (4, StepState::Succeeded)],
            1,
        )?;
        let before = frame.clone();
        check_assert_eq!(
            frame.rearm_handled_failure(&wf, CONTROL, failed),
            Err(CoreError::InvalidCompiledWorkflow {
                reason: REARM_ERROR
            })
        );
        check_assert_eq!(frame, before);
    }
    Ok(())
}

#[test]
fn rejected_failed_step_not_failed_state_leaves_frame_unchanged() -> Result<(), String> {
    let wf = plan(&[(1, 2)])?;
    let mut frame = frame_with(
        &wf,
        &[
            (0, StepState::Succeeded),
            (2, StepState::Succeeded),
            (4, StepState::Succeeded),
        ],
        1,
    )?;
    let before = frame.clone();
    check_assert_eq!(
        frame.rearm_handled_failure(&wf, CONTROL, BODY),
        Err(CoreError::InvalidCompiledWorkflow {
            reason: REARM_ERROR
        })
    );
    check_assert_eq!(frame, before);
    Ok(())
}

#[test]
fn rejected_missing_handler_leaves_frame_unchanged() -> Result<(), String> {
    let wf = plan(&[])?;
    let mut frame = frame_with(
        &wf,
        &[
            (0, StepState::Succeeded),
            (1, StepState::Failed),
            (4, StepState::Succeeded),
        ],
        1,
    )?;
    let before = frame.clone();
    check_assert_eq!(
        frame.rearm_handled_failure(&wf, CONTROL, BODY),
        Err(CoreError::InvalidCompiledWorkflow {
            reason: REARM_ERROR
        })
    );
    check_assert_eq!(frame, before);
    Ok(())
}

#[test]
fn rejected_backwards_handler_never_compiles() {
    assert!(matches!(
        plan(&[(2, 1)]),
        Err(error) if error == format!("backward edge from {H2:?} to {BODY:?}")
    ));
}

#[test]
fn rejected_out_of_region_handler_leaves_frame_unchanged() -> Result<(), String> {
    let wf = plan(&[(1, 5)])?;
    let mut frame = frame_with(
        &wf,
        &[
            (0, StepState::Succeeded),
            (1, StepState::Failed),
            (4, StepState::Succeeded),
        ],
        1,
    )?;
    let before = frame.clone();
    check_assert_eq!(
        frame.rearm_handled_failure(&wf, CONTROL, BODY),
        Err(CoreError::InvalidCompiledWorkflow {
            reason: REARM_ERROR
        })
    );
    check_assert_eq!(frame, before);
    Ok(())
}

#[test]
fn rejected_nonterminal_handler_leaves_frame_unchanged() -> Result<(), String> {
    let wf = plan(&[(1, 2)])?;
    let mut frame = frame_with(
        &wf,
        &[
            (0, StepState::Succeeded),
            (1, StepState::Failed),
            (4, StepState::Succeeded),
        ],
        1,
    )?;
    let before = frame.clone();
    check_assert_eq!(
        frame.rearm_handled_failure(&wf, CONTROL, BODY),
        Err(CoreError::InvalidCompiledWorkflow {
            reason: REARM_ERROR
        })
    );
    check_assert_eq!(frame, before);
    Ok(())
}

#[test]
fn rejected_mid_chain_missing_handler_leaves_frame_unchanged() -> Result<(), String> {
    let wf = plan(&[(1, 2)])?;
    let mut frame = frame_with(
        &wf,
        &[
            (0, StepState::Succeeded),
            (1, StepState::Failed),
            (2, StepState::Failed),
            (4, StepState::Succeeded),
        ],
        1,
    )?;
    let before = frame.clone();
    check_assert_eq!(
        frame.rearm_handled_failure(&wf, CONTROL, BODY),
        Err(CoreError::InvalidCompiledWorkflow {
            reason: REARM_ERROR
        })
    );
    check_assert_eq!(frame, before);
    Ok(())
}
