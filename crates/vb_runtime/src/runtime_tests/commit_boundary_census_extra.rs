use vb_core::workflow::{CompiledInputConstraint, CompiledInputSlot, ErrorRouting, InputSlotKind};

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
            let ask = shape.ask_step().get();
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
            let mut nodes = vec![set_const(0, 0, 0, 1), action];
            if shape == Shape::RetryAsk {
                nodes.push(set_const(2, 0, 0, ask));
            }
            nodes.extend([
                node(
                    StepIdx::new(ask),
                    CompiledNodeKind::Ask {
                        prompt: SlotIdx::ZERO,
                        timeout_slot: Option::<SlotIdx>::None.into(),
                    },
                    Some(SlotIdx::new(2)),
                    Some(StepIdx::new(ask + 1)),
                ),
                node(
                    StepIdx::new(ask + 1),
                    CompiledNodeKind::AskResume {
                        answer: SlotIdx::new(2),
                    },
                    None,
                    Some(StepIdx::new(ask + 2)),
                ),
                finish(ask + 2, 2),
            ]);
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
    with_test_time(at, Some(1_000), || {
        census(Shape::HandlerAction)?;
        fault_census(Shape::HandlerAction)
    })
}

#[test]
fn commit_boundary_census_ask_deadline_recovers_at_every_boundary() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || {
        census(Shape::AskDeadline)?;
        fault_census(Shape::AskDeadline)
    })
}

fn drive_fault(
    runtime: &mut Runtime,
    db: &FjallJournal,
    shape: Shape,
) -> Result<Vec<(&'static str, usize)>, String> {
    runtime
        .tick_all()
        .map_err(|error| format!("activate: {error:?}"))?;
    let mut stimuli = Vec::new();
    if runtime.counters_snapshot().runs_completed == 0 {
        let delivery = match shape {
            Shape::AskDeadline => {
                runtime
                    .lookup_pending_ask_ticket(TRACE_RUN, shape.ask_step())
                    .ok_or("missing pending Ask")?;
                Delivery::Advance(
                    runtime
                        .capture_timer_entry(TRACE_RUN)
                        .map_err(|e| format!("missing Ask timer: {e:?}"))?,
                )
            }
            Shape::HandlerAction => Delivery::Fail(
                runtime
                    .lookup_pending_action_ticket(TRACE_RUN, 1)
                    .ok_or("missing pending action")?,
            ),
            _ => return Err("unexpected fault shape".into()),
        };
        stimuli.push((delivery.label(), durable_len(db)?));
        deliver(runtime, delivery, shape)?;
    }
    runtime
        .tick_all()
        .map_err(|error| format!("after delivery: {error:?}"))?;
    let counts = runtime.counters_snapshot();
    let expected = if shape == Shape::AskDeadline {
        (0, 1)
    } else {
        (1, 0)
    };
    if (counts.runs_completed, counts.runs_failed) != expected {
        return Err(format!("expected {expected:?}, got {counts:?}"));
    }
    Ok(stimuli)
}

fn fault_census(shape: Shape) -> TestCaseResult {
    let reference = reference_with(shape, drive_fault)?;
    let rows = &reference.rows;
    match shape {
        Shape::AskDeadline => {
            prop_assert_eq!(reference.boundaries.as_slice(), &[4, 13, 16]);
            prop_assert!(
                matches!(rows.as_slice(), [..,
                JournalEvent::AskScheduledEvent { step, attempt: 1, .. },
                JournalEvent::AskTimedOutEvent { step: expired, attempt: 1, .. },
                JournalEvent::RunFailedEvent { attempt: 1, .. },
                JournalEvent::RetryCheckpoint { step: retried, attempt: 2, .. }
            ] if *step == shape.ask_step() && step == expired && step == retried),
                "wrong timeout history: {rows:?}"
            );
        }
        Shape::HandlerAction => {
            prop_assert_eq!(reference.boundaries.as_slice(), &[4, 9, 10, 13]);
            prop_assert!(
                matches!(rows.as_slice(), [..,
                JournalEvent::ActionScheduledTicket { ticket, .. },
                JournalEvent::ActionFailedEvent { step, attempt: 1, .. },
                JournalEvent::StepStarted { step: handler, .. },
                JournalEvent::StepSucceeded { step: succeeded, .. },
                JournalEvent::RunFinished { result: SlotIdx::ZERO, .. }
            ] if ticket.step == *step && step.get() == 1 && handler.get() == 3 && handler == succeeded),
                "wrong handler history: {rows:?}"
            );
        }
        _ => return Err(TestCaseError::fail("unexpected fault shape")),
    }
    for &length in &reference.boundaries {
        let recovered = recover_with(&reference, shape, length, drive_fault)?;
        if length == rows.len() {
            prop_assert_eq!(recovered.product, "CannotResume(terminal_state)");
        } else {
            prop_assert_eq!(recovered.product, "Resumable", "{:?} cut {}", shape, length);
            prop_assert_eq!(
                recovered.driven.map_err(TestCaseError::fail)?,
                reference
                    .stimuli
                    .iter()
                    .copied()
                    .filter(|(_, at)| *at >= length)
                    .collect::<Vec<_>>()
            );
        }
        prop_assert_eq!(&recovered.combined, rows, "{:?} cut {}", shape, length);
    }
    Ok(())
}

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

fn check_answered_frame(
    runtime: &Runtime,
    action_taint: Taint,
    expected: (StepIdx, u64),
) -> TestCaseResult {
    let crate::recovery::RuntimeRecoveryProduct::Resumable(product) =
        runtime.recover_product(TRACE_RUN)?
    else {
        return Err(TestCaseError::fail("answered ask was not resumable"));
    };
    let frame = product.into_recover_command().frame;
    prop_assert_eq!((frame.pc(), frame.executed()), expected);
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
        census(shape)?;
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
        check_answered_frame(&runtime, Taint::Clean, (StepIdx::new(4), 4))?;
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
        census(Shape::HandlerAsk)?;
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
        check_answered_frame(&runtime, Taint::Secret, (StepIdx::new(3), 3))?;
        runtime.recover_and_resume(TRACE_RUN)?;
        prop_assert_eq!(db.events_for_run_full(TRACE_RUN)?, answered);
        runtime.tick_all()?;
        prop_assert_eq!(runtime.counters_snapshot().runs_completed, 1);
        prop_assert_eq!(db.events_for_run_full(TRACE_RUN)?, rows);
        Ok(())
    })
}
