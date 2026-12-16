// Child of commit_boundary_census. Exercise retained inputs, timed asks and
// successful actions with an unused error handler. HandlerAsk also tests the
// durable cut after an answer, when both external values must survive replay.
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
        Shape::HandlerAsk | Shape::RetryAsk => {
            let mut action = do_at(1, 2);
            if shape == Shape::HandlerAsk {
                action.routing.error = ErrorRouting::Handler {
                    handler: StepIdx::new(5),
                    error_slot: None,
                };
            } else {
                action.retry = Some(vb_core::workflow::CompiledRetryPolicy {
                    max_attempts: 3,
                    delay_ms: 100,
                });
            }
            let mut nodes = vec![
                set_const(0, 0, 0, 1),
                action,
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
            ];
            if shape == Shape::HandlerAsk {
                nodes.push(finish(5, 0));
            }
            (nodes, 3, vec![ConstValue::I64(0)], false)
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

// Finish reads only the answer. Give the action a distinct taint so that
// losing its output or replacing its taint is observable before the next tick.
fn secret_action_reference() -> TraceResult<(Vec<JournalEvent>, RunInputsRecord)> {
    let dir = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let mut runtime = strict_runtime(StorageRuntimeJournal::shared_strict(db.clone()))?;
    submit(&db, &mut runtime, Shape::HandlerAsk)?;
    runtime.tick_all()?;
    let Some(Delivery::Complete(ticket)) = next_delivery(&runtime, Shape::HandlerAsk) else {
        return Err(TestCaseError::fail("expected a pending action"));
    };
    let value = output_value(Shape::HandlerAsk);
    runtime.complete_action_with_output(
        ticket,
        vb_core::action::ActionOutputReady {
            output_slot: SlotIdx::new(1),
            value,
            taint: Taint::Secret,
            encoded_len: encoded_len(&value),
        },
    )?;
    drive(&mut runtime, &db, Shape::HandlerAsk).map_err(TestCaseError::fail)?;
    let inputs = db
        .run_inputs(TRACE_RUN)?
        .ok_or_else(|| TestCaseError::fail("missing retained inputs"))?;
    Ok((db.events_for_run_full(TRACE_RUN)?, inputs))
}

fn check_answered_frame(runtime: &Runtime, action_taint: Taint) -> TestCaseResult {
    let crate::recovery::RuntimeRecoveryProduct::Resumable(product) =
        runtime.recover_product(TRACE_RUN)?
    else {
        return Err(TestCaseError::fail("answered ask was not resumable"));
    };
    let frame = product.into_recover_command().frame;
    prop_assert_eq!((frame.pc(), frame.executed()), (StepIdx::new(3), 3));
    prop_assert_eq!(frame.max_parallel_in_flight(), 0);
    prop_assert_eq!(frame.read_slot(SlotIdx::new(1))?, &SlotValue::I64(99));
    prop_assert_eq!(frame.read_taint(SlotIdx::new(1))?, action_taint);
    prop_assert_eq!(frame.read_slot(SlotIdx::new(2))?, &SlotValue::I64(7));
    prop_assert_eq!(frame.read_taint(SlotIdx::new(2))?, Taint::Clean);
    Ok(())
}

#[test]
fn commit_boundary_census_retry_action_ask_resumes_after_answer() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || -> TestCaseResult {
        let shape = Shape::RetryAsk;
        let reference = reference_run(shape)?;
        let length = crash_boundaries(&reference).into_iter().find(|&length| {
            length.checked_sub(1).and_then(|index| reference.rows.get(index)).is_some_and(|row| {
                matches!(row, JournalEvent::StepSucceeded { step, .. } if *step == shape.ask_step())
            })
        }).ok_or_else(|| TestCaseError::fail("missing answered ask commit after retry"))?;
        let answered = reference
            .rows
            .get(..length)
            .ok_or_else(|| TestCaseError::fail("short ask history"))?;
        prop_assert!(answered.iter().any(|row| {
            matches!(row, JournalEvent::ActionCompletedEnvelope { ticket, .. } if ticket.attempt == 2)
        }), "the action must have completed on its retry");
        let admission = reference
            .rows
            .get(..reference.admission_len())
            .ok_or_else(|| TestCaseError::fail("short admission"))?;
        let dir = tempfile::tempdir()?;
        let db = seed(
            dir.path(),
            &shape.workflow()?,
            &shape.contracts(),
            &reference.inputs,
            admission,
            answered,
        )?;
        let mut runtime = strict_runtime(StorageRuntimeJournal::shared_strict(db.clone()))?;
        check_answered_frame(&runtime, Taint::Clean)?;
        runtime.recover_and_resume(TRACE_RUN)?;
        runtime.tick_all()?;
        prop_assert_eq!(runtime.counters_snapshot().runs_completed, 1);
        prop_assert_eq!(db.events_for_run_full(TRACE_RUN)?, reference.rows);
        Ok(())
    })
}

#[test]
fn commit_boundary_census_handler_action_ask_recovers_at_every_boundary() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || -> TestCaseResult {
        census_exact(Shape::HandlerAsk)?;
        let (rows, inputs) = secret_action_reference()?;
        prop_assert_eq!(rows.len(), 20);
        let admission = rows
            .get(..4)
            .ok_or_else(|| TestCaseError::fail("short admission"))?;
        let answered = rows
            .get(..15)
            .ok_or_else(|| TestCaseError::fail("short ask history"))?;
        let dir = tempfile::tempdir()?;
        drop(seed(
            dir.path(),
            &Shape::HandlerAsk.workflow()?,
            &Shape::HandlerAsk.contracts(),
            &inputs,
            admission,
            answered,
        )?);
        let db = Arc::new(FjallJournal::open(dir.path(), None)?);
        let mut runtime = strict_runtime(StorageRuntimeJournal::shared_strict(db.clone()))?;
        check_answered_frame(&runtime, Taint::Secret)?;
        runtime.recover_and_resume(TRACE_RUN)?;
        prop_assert_eq!(db.events_for_run_full(TRACE_RUN)?, answered);
        runtime.tick_all()?;
        prop_assert_eq!(runtime.counters_snapshot().runs_completed, 1);
        prop_assert_eq!(db.events_for_run_full(TRACE_RUN)?, rows);
        Ok(())
    })
}
