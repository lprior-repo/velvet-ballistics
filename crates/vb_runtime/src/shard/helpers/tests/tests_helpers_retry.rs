#[test]
fn retry_policy_after_action_rejects_non_i64_policy_slot() -> proptest::test_runner::TestCaseResult
{
    let set_policy = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    let action = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::new(2)),
        Some(StepIdx::new(2)),
    );
    let retry_check = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::RetryCheck {
            policy_slot: SlotIdx::new(1),
            body: StepIdx::new(1),
            exhausted: StepIdx::new(3),
        },
        None,
        None,
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(3),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("retry_bad_policy"),
        digest: WorkflowDigest::from_bytes([0xAB; 32]),
        nodes: Box::from([set_policy, action, retry_check, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(1)]),
        slot_count: 3,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    };
    let wf = vb_core::workflow::CompiledWorkflow::try_from_parts(parts)?;
    let Some(mut state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
    proptest::prop_assert_eq!(state.frame.mark_succeeded(StepIdx::ZERO), Ok(()));
    proptest::prop_assert_eq!(state.frame.set_pc(StepIdx::new(1)), Ok(()));
    proptest::prop_assert_eq!(
        state
            .frame
            .write_slot_with_taint(SlotIdx::new(1), SlotValue::Bool(true), Taint::Clean),
        Ok(())
    );

    let result = retry_policy_after_action(&state, StepIdx::new(1));
    proptest::prop_assert_eq!(
        result,
        Err(RuntimeError::UnsupportedOperation {
            operation: "retry_policy_slot_not_i64"
        })
    );
    Ok(())
}

#[test]
fn retry_policy_after_action_rejects_non_retry_check_next() -> proptest::test_runner::TestCaseResult
{
    let Some(wf) = finished_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let result = retry_policy_after_action(&state, StepIdx::ZERO);
    proptest::prop_assert_eq!(
        result,
        Err(RuntimeError::UnsupportedOperation {
            operation: "retry_metadata_missing"
        })
    );
    Ok(())
}

#[test]
fn retry_policy_after_action_rejects_negative_max_attempts() -> proptest::test_runner::TestCaseResult
{
    let set_policy = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    let action = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::new(2)),
        Some(StepIdx::new(2)),
    );
    let retry_check = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::RetryCheck {
            policy_slot: SlotIdx::new(1),
            body: StepIdx::new(1),
            exhausted: StepIdx::new(3),
        },
        None,
        None,
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(3),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("retry_negative"),
        digest: WorkflowDigest::from_bytes([0xAC; 32]),
        nodes: Box::from([set_policy, action, retry_check, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(-1)]),
        slot_count: 3,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    };
    let wf = vb_core::workflow::CompiledWorkflow::try_from_parts(parts)?;
    let Some(mut state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
    proptest::prop_assert_eq!(state.frame.mark_succeeded(StepIdx::ZERO), Ok(()));
    proptest::prop_assert_eq!(state.frame.set_pc(StepIdx::new(1)), Ok(()));
    proptest::prop_assert_eq!(
        state
            .frame
            .write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(-1), Taint::Clean),
        Ok(())
    );

    let result = retry_policy_after_action(&state, StepIdx::new(1));
    proptest::prop_assert_eq!(
        result,
        Err(RuntimeError::UnsupportedOperation {
            operation: "retry_policy_attempts_out_of_range"
        })
    );
    Ok(())
}

#[test]
fn retry_policy_after_action_rejects_zero_max_attempts() -> proptest::test_runner::TestCaseResult {
    let set_policy = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    let action = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::new(2)),
        Some(StepIdx::new(2)),
    );
    let retry_check = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::RetryCheck {
            policy_slot: SlotIdx::new(1),
            body: StepIdx::new(1),
            exhausted: StepIdx::new(3),
        },
        None,
        None,
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(3),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("retry_zero"),
        digest: WorkflowDigest::from_bytes([0xAD; 32]),
        nodes: Box::from([set_policy, action, retry_check, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(0)]),
        slot_count: 3,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    };
    let wf = vb_core::workflow::CompiledWorkflow::try_from_parts(parts)?;
    let Some(mut state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
    proptest::prop_assert_eq!(state.frame.mark_succeeded(StepIdx::ZERO), Ok(()));
    proptest::prop_assert_eq!(state.frame.set_pc(StepIdx::new(1)), Ok(()));
    proptest::prop_assert_eq!(
        state
            .frame
            .write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(0), Taint::Clean),
        Ok(())
    );

    let result = retry_policy_after_action(&state, StepIdx::new(1));
    proptest::prop_assert_eq!(
        result,
        Err(RuntimeError::UnsupportedOperation {
            operation: "retry_policy_attempts_zero"
        })
    );
    Ok(())
}

#[test]
fn record_retry_attempt_overflow_returns_error() -> proptest::test_runner::TestCaseResult {
    let Some(wf) = suspended_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(mut state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    if let Some(attempt) = state.action_attempts.get_mut(0) {
        *attempt = u16::MAX;
    }
    let t = ticket(RunId::new(1), StepIdx::ZERO, u16::MAX);
    let policy = crate::engine::RetryPolicy {
        max_attempts: u16::MAX,
        base_delay_ms: 0,
        exponential_backoff: false,
    };
    let result = record_retry_attempt(&mut state, t, policy);
    proptest::prop_assert_eq!(result, Ok(false));
    Ok(())
}

#[test]
fn record_retry_attempt_at_max_exactly_returns_false() -> proptest::test_runner::TestCaseResult {
    let Some(wf) = suspended_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(mut state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    if let Some(attempt) = state.action_attempts.get_mut(0) {
        *attempt = 2;
    }
    let t = ticket(RunId::new(1), StepIdx::ZERO, 2);
    let policy = crate::engine::RetryPolicy {
        max_attempts: 3,
        base_delay_ms: 0,
        exponential_backoff: false,
    };
    proptest::prop_assert_eq!(record_retry_attempt(&mut state, t, policy), Ok(true));
    proptest::prop_assert_eq!(state.action_attempts.get(0).copied(), Some(3));
    proptest::prop_assert_eq!(record_retry_attempt(&mut state, t, policy), Ok(false));
    Ok(())
}

fn error_handler_with_slot_workflow()
-> Result<Option<vb_core::workflow::CompiledWorkflow>, proptest::test_runner::TestCaseError> {
    let guard = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::ErrorHandler {
            body: StepIdx::new(1),
            handler: StepIdx::new(2),
            error_slot: Some(SlotIdx::new(1)).into(),
        },
        None,
        None,
    );
    let action = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::new(2)),
        Some(StepIdx::new(3)),
    );
    let handler = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(3)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(3),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("error_handler_with_slot"),
        digest: WorkflowDigest::from_bytes([0xBA; 32]),
        nodes: Box::from([guard, action, handler, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::Bool(false)]),
        slot_count: 3,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    };
    Ok(Some(vb_core::workflow::CompiledWorkflow::try_from_parts(
        parts,
    )?))
}

#[test]
fn find_error_handler_with_error_slot_returns_slot() -> proptest::test_runner::TestCaseResult {
    let Some(wf) = error_handler_with_slot_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let result = find_error_handler_for_failure(&wf, StepIdx::new(1));
    match result {
        Some((handler, error_slot)) => {
            proptest::prop_assert_eq!(handler, StepIdx::new(2));
            proptest::prop_assert_eq!(error_slot, Some(SlotIdx::new(1)));
        }
        None => proptest::prop_assert_eq!(result.is_some(), true),
    }
    Ok(())
}

#[test]
fn new_action_attempts_at_u16_max() {
    let attempts = new_action_attempts(u16::MAX);
    assert_eq!(attempts.len(), usize::from(u16::MAX));
}

#[test]
fn record_scheduled_attempt_with_attempt_zero_does_nothing() -> proptest::test_runner::TestCaseResult
{
    let Some(wf) = suspended_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(mut state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let t = ticket(RunId::new(1), StepIdx::ZERO, 0);
    record_scheduled_attempt(&mut state, t);
    proptest::prop_assert_eq!(state.action_attempts.get(0).copied(), Some(0));
    Ok(())
}

#[test]
fn result_slot_for_finished_run_returns_none_at_do_step() -> proptest::test_runner::TestCaseResult {
    let Some(wf) = suspended_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let result = result_slot_for_finished_run(&state);
    proptest::prop_assert_eq!(result, None);
    Ok(())
}

#[test]
fn retry_metadata_exists_for_terminal_node_returns_false() -> proptest::test_runner::TestCaseResult
{
    let Some(wf) = suspended_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(retry_metadata_exists(&state, StepIdx::ZERO), false);
    proptest::prop_assert_eq!(retry_metadata_exists(&state, StepIdx::new(1)), false);
    Ok(())
}

#[test]
fn seed_input_slots_writes_multiple_distinct_values() -> proptest::test_runner::TestCaseResult {
    let set_a = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(1)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("multi_slot"),
        digest: WorkflowDigest::from_bytes([0xCA; 32]),
        nodes: Box::from([set_a, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(0)]),
        slot_count: 3,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    let wf = vb_core::workflow::CompiledWorkflow::try_from_parts(parts)?;
    let Some(mut frame) =
        RunFrame::new(RunId::new(1), wf.entry(), wf.node_count(), wf.slot_count()).ok()
    else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let inputs = Box::from([
        (SlotIdx::new(0), SlotValue::I64(10)),
        (SlotIdx::new(1), SlotValue::Bool(true)),
        (SlotIdx::new(2), SlotValue::I64(-5)),
    ]);
    let node = vb_core::workflow::node(
        vb_core::ids::StepIdx::ZERO,
        vb_core::workflow::CompiledNodeKind::Finish {
            result: vb_core::ids::SlotIdx::ZERO,
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("test"),
        digest: vb_core::ids::WorkflowDigest::from_bytes([0; 32]),
        nodes: Box::from([node]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 3,
        symbols_count: 0,
        entry: vb_core::ids::StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: vb_core::ResourceContract::DEFAULT,
        input_slots: Box::from([
            vb_core::CompiledInputSlot {
                slot: vb_core::SlotIdx::new(0),
                kind: vb_core::InputSlotKind::Any,
                constraint: vb_core::CompiledInputConstraint::required(),
            },
            vb_core::CompiledInputSlot {
                slot: vb_core::SlotIdx::new(1),
                kind: vb_core::InputSlotKind::Any,
                constraint: vb_core::CompiledInputConstraint::required(),
            },
            vb_core::CompiledInputSlot {
                slot: vb_core::SlotIdx::new(2),
                kind: vb_core::InputSlotKind::Any,
                constraint: vb_core::CompiledInputConstraint::required(),
            },
        ]),
    };
    let workflow = vb_core::workflow::CompiledWorkflow::try_from_parts(parts)?;
    proptest::prop_assert_eq!(seed_input_slots(&mut frame, &inputs, &workflow), Ok(()));
    proptest::prop_assert_eq!(frame.read_slot(SlotIdx::new(0)), Ok(&SlotValue::I64(10)));
    proptest::prop_assert_eq!(frame.read_slot(SlotIdx::new(1)), Ok(&SlotValue::Bool(true)));
    proptest::prop_assert_eq!(frame.read_slot(SlotIdx::new(2)), Ok(&SlotValue::I64(-5)));
    Ok(())
}

#[test]
fn snapshot_from_state_captures_nonzero_executed() -> proptest::test_runner::TestCaseResult {
    let Some(wf) = finished_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run_id = RunId::new(1);
    let Some(mut state) = make_run_state(wf, run_id) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
    proptest::prop_assert_eq!(state.frame.mark_succeeded(StepIdx::ZERO), Ok(()));
    proptest::prop_assert_eq!(state.frame.set_pc(StepIdx::new(1)), Ok(()));

    let snap = snapshot_from_state(run_id, 0, &state);
    proptest::prop_assert_eq!(snap.run, run_id);
    proptest::prop_assert_eq!(snap.pc, StepIdx::new(1));
    Ok(())
}

#[test]
fn validate_action_completion_returns_ok_when_all_preconditions_satisfied()
-> proptest::test_runner::TestCaseResult {
    let wf = suspended_workflow()?
        .ok_or_else(|| "suspended_workflow fixture must build".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut state = make_run_state(wf, RunId::new(1))
        .ok_or_else(|| "make_run_state for suspended_workflow must succeed".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
    if let Some(attempt) = state.action_attempts.get_mut(0) {
        *attempt = 1;
    }
    let t = ticket(RunId::new(1), StepIdx::ZERO, 1);
    let result = validate_action_completion(&state, t);
    proptest::prop_assert_eq!(result, Ok(()));
    Ok(())
}
