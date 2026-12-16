// Child of commit_boundary_census. Shapes that scalar replay refuses. Scalar
// replay is used only when eligible() in vb_storage/src/recovery/complete_scalar.rs
// holds. Each shape here breaks one of its conditions:
//   input_action, input_ask, input_wait  an input slot is declared, and the admission
//                                        input digest is no longer the empty digest
//   handler_action                       a Do node has an error handler (not taken)
//   handler_action_ask                   the same handler, followed by an ask
// ask_deadline was refused too until timed asks joined scalar replay. It stays
// here as the timed-ask case.
use vb_core::workflow::{CompiledInputConstraint, CompiledInputSlot, ErrorRouting, InputSlotKind};

// Builds the workflow for one of the shapes above. Input slot 0 is declared
// for the three input shapes and is bound to input_value() at submission.
pub(super) fn workflow(shape: Shape) -> TraceResult<CompiledWorkflow> {
    let do_at = |step: u16, next: u16| {
        node(
            StepIdx::new(step),
            CompiledNodeKind::Do {
                action: ActionId::new(0),
                input: SlotIdx::ZERO,
            },
            Some(SlotIdx::new(1)),
            Some(StepIdx::new(next)),
        )
    };
    let finish = |step: u16, slot: u16| {
        node(
            StepIdx::new(step),
            CompiledNodeKind::Finish {
                result: SlotIdx::new(slot),
            },
            None,
            None,
        )
    };
    let set_const = |step: u16, slot: u16, constant: u16, next: u16| {
        node(
            StepIdx::new(step),
            CompiledNodeKind::SetConst {
                value: ConstIdx::new(constant),
            },
            Some(SlotIdx::new(slot)),
            Some(StepIdx::new(next)),
        )
    };
    let (nodes, slot_count, constants, input) = match shape {
        Shape::InputAction => (vec![do_at(0, 1), finish(1, 1)], 2, Vec::new(), true),
        Shape::InputAsk => (
            vec![
                node(
                    StepIdx::ZERO,
                    CompiledNodeKind::Ask {
                        prompt: SlotIdx::ZERO,
                        timeout_slot: Option::<SlotIdx>::None.into(),
                    },
                    Some(SlotIdx::new(2)),
                    Some(StepIdx::new(1)),
                ),
                node(
                    StepIdx::new(1),
                    CompiledNodeKind::AskResume {
                        answer: SlotIdx::new(2),
                    },
                    None,
                    Some(StepIdx::new(2)),
                ),
                finish(2, 2),
            ],
            3,
            Vec::new(),
            true,
        ),
        Shape::InputWait => (
            vec![
                set_const(0, 1, 0, 1),
                node(
                    StepIdx::new(1),
                    CompiledNodeKind::WaitUntil {
                        deadline_slot: SlotIdx::new(1),
                    },
                    None,
                    Some(StepIdx::new(2)),
                ),
                finish(2, 1),
            ],
            2,
            vec![ConstValue::I64(0)],
            true,
        ),
        Shape::HandlerAction => {
            let mut handled = do_at(1, 2);
            handled.routing.error = ErrorRouting::Handler {
                handler: StepIdx::new(3),
                error_slot: None,
            };
            (
                vec![set_const(0, 0, 0, 1), handled, finish(2, 1), finish(3, 0)],
                2,
                vec![ConstValue::I64(0)],
                false,
            )
        }
        Shape::AskDeadline => (
            vec![
                set_const(0, 0, 0, 1),
                set_const(1, 1, 1, 2),
                node(
                    StepIdx::new(2),
                    CompiledNodeKind::Ask {
                        prompt: SlotIdx::ZERO,
                        timeout_slot: Some(SlotIdx::new(1)).into(),
                    },
                    Some(SlotIdx::new(2)),
                    Some(StepIdx::new(3)),
                ),
                node(
                    StepIdx::new(3),
                    CompiledNodeKind::AskResume {
                        answer: SlotIdx::new(2),
                    },
                    None,
                    Some(StepIdx::new(4)),
                ),
                finish(4, 2),
            ],
            3,
            vec![ConstValue::I64(0), ConstValue::I64(1)],
            false,
        ),
        Shape::HandlerAsk => {
            let mut handled = do_at(1, 2);
            handled.routing.error = ErrorRouting::Handler {
                handler: StepIdx::new(5),
                error_slot: None,
            };
            (
                vec![
                    set_const(0, 0, 0, 1),
                    handled,
                    node(
                        StepIdx::new(2),
                        CompiledNodeKind::Ask {
                            prompt: SlotIdx::ZERO,
                            timeout_slot: Option::<SlotIdx>::None.into(),
                        },
                        Some(SlotIdx::new(2)),
                        Some(StepIdx::new(3)),
                    ),
                    node(
                        StepIdx::new(3),
                        CompiledNodeKind::AskResume {
                            answer: SlotIdx::new(2),
                        },
                        None,
                        Some(StepIdx::new(4)),
                    ),
                    finish(4, 2),
                    finish(5, 0),
                ],
                3,
                vec![ConstValue::I64(0)],
                false,
            )
        }
        Shape::Ask | Shape::Action | Shape::Wait | Shape::Retry | Shape::Pure | Shape::Repeat => {
            return Err(TestCaseError::fail("not an extra shape"));
        }
    };
    let input_slots: Box<[CompiledInputSlot]> = if input {
        Box::from([CompiledInputSlot {
            slot: SlotIdx::ZERO,
            kind: InputSlotKind::Any,
            constraint: CompiledInputConstraint::required(),
        }])
    } else {
        Box::from([])
    };
    let mut parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: shape.name().into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        nodes: Box::from(nodes),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from(constants),
        slot_count,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots,
    };
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&postcard::to_allocvec(&parts)?).into());
    Ok(CompiledWorkflow::try_from_parts(parts)?)
}

#[test]
fn commit_boundary_census_input_action_recovers_at_every_boundary() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || census(Shape::InputAction))
}

#[test]
fn commit_boundary_census_input_ask_recovers_at_every_boundary() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || census(Shape::InputAsk))
}

#[test]
fn commit_boundary_census_input_wait_recovers_at_every_boundary() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || census(Shape::InputWait))
}

#[test]
fn commit_boundary_census_handler_action_recovers_at_every_boundary() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || census(Shape::HandlerAction))
}

#[test]
fn commit_boundary_census_ask_deadline_recovers_at_every_boundary() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || census(Shape::AskDeadline))
}

// KNOWN DEFECT (open): after the ask is answered, recovery of a plan whose
// action has an error handler is refused, so the run cannot continue from that
// boundary. Step accounting is not involved. See docs/proof-gaps.md.
const HANDLER_ASK_OPEN_FINDINGS: [&str; 2] = [
    "len 15: product Err(Recovery { error: \"replay divergence at step StepIdx(1): replay blocked by non-deterministic Do step\" }) at a legal boundary",
    "len 15: first difference at row 15: got None want Some(Proj { kind: \"StepStarted\", step: Some(\"StepIdx(3)\"), attempt: Some(\"1\"), slot: None, value: None }) (lengths 15 vs 20)",
];

// Every boundary before the answered ask recovers. The table above pins the
// one that does not, so a fix or a new loss changes the observed set.
#[test]
fn commit_boundary_census_handler_action_ask_findings_are_pinned() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || -> TestCaseResult {
        let (findings, table) = census_findings(Shape::HandlerAsk)?;
        let pinned: Vec<String> = HANDLER_ASK_OPEN_FINDINGS
            .iter()
            .map(|finding| (*finding).to_string())
            .collect();
        prop_assert_eq!(findings, pinned, "full table:\n{}", table);
        Ok(())
    })
}
