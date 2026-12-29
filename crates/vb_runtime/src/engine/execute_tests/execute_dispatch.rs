#[test]
fn execute_nop_returns_continue_or_budget_exhausted() -> proptest::test_runner::TestCaseResult {
    let node0 = nop_forward(0, 1);
    let node1 = finish_node(1, 0);
    let wf = make_workflow(vec![node0, node1], 4, &[0])?;
    let mut run = make_run(4, 2)?;
    let mut store = ValueStore::new();
    let mut cs = CollectStates::new();
    let n = match wf.node(StepIdx::ZERO) {
        Some(n) => n,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let result = execute_node_full(
        &wf,
        &mut run,
        &mut store,
        n,
        &[],
        RetryPolicy::NEVER,
        &mut cs,
        &CapabilitySet::empty(),
        1,
    );
    match result {
        Ok(RuntimeSignal::Continue) => {}
        other => {
            let msg = format!("expected Continue, got {other:?}");
            return Err(proptest::test_runner::TestCaseError::fail(msg));
        }
    }
    Ok(())
}

#[test]
fn execute_jump_falls_through_to_step_once() -> proptest::test_runner::TestCaseResult {
    let node0 = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::Jump {
            target: StepIdx::new(1),
        },
        None,
        None,
    );
    let node1 = finish_node(1, 0);
    let wf = make_workflow(vec![node0, node1], 4, &[0])?;
    let mut run = make_run(4, 2)?;
    let mut store = ValueStore::new();
    let mut cs = CollectStates::new();
    let n = match wf.node(StepIdx::ZERO) {
        Some(n) => n,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let result = execute_node_full(
        &wf,
        &mut run,
        &mut store,
        n,
        &[],
        RetryPolicy::NEVER,
        &mut cs,
        &CapabilitySet::empty(),
        1,
    );
    match result {
        Ok(RuntimeSignal::Continue) => {}
        other => {
            let msg = format!("expected Continue, got {other:?}");
            return Err(proptest::test_runner::TestCaseError::fail(msg));
        }
    }
    Ok(())
}

#[test]
fn execute_do_without_contract_rejects_without_ticket() -> proptest::test_runner::TestCaseResult {
    let node = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::Do {
            action: ActionId::new(5),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    let wf = make_workflow(vec![node, finish_node(1, 1)], 4, &[0])?;
    let mut run = make_run(4, 2)?;
    proptest::prop_assert_eq!(run.write_slot(SlotIdx::new(0), SlotValue::I64(0)), Ok(()));
    let mut store = ValueStore::new();
    let mut cs = CollectStates::new();
    let n = match wf.node(StepIdx::ZERO) {
        Some(n) => n,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let result = execute_node_full(
        &wf,
        &mut run,
        &mut store,
        n,
        &[],
        RetryPolicy::NEVER,
        &mut cs,
        &CapabilitySet::empty(),
        1,
    );
    match result {
        Err(RuntimeEngineError::Core(vb_core::EngineError::CapabilityDenied {
            action, ..
        })) => {
            proptest::prop_assert_eq!(action, ActionId::new(5));
        }
        other => {
            let msg = format!("expected CapabilityDenied, got {other:?}");
            return Err(proptest::test_runner::TestCaseError::fail(msg));
        }
    }
    Ok(())
}

#[test]
fn execute_do_with_known_contract_returns_awaiting_action() -> proptest::test_runner::TestCaseResult
{
    let node = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::Do {
            action: ActionId::new(1),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    let wf = make_workflow(vec![node, finish_node(1, 1)], 4, &[0])?;
    let mut run = make_run(4, 2)?;
    proptest::prop_assert_eq!(run.write_slot(SlotIdx::new(0), SlotValue::I64(10)), Ok(()));
    let mut store = ValueStore::new();
    let mut cs = CollectStates::new();
    let n = match wf.node(StepIdx::ZERO) {
        Some(n) => n,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let contracts: Vec<ActionContract> = vec![
        ActionContract {
            id: ActionId::new(0),
            name: ActionName::new("test-action")?,
            input_slot_count: 0,
            output_slot_count: 0,
            max_input_bytes: 0,
            max_output_bytes: 0,
            timeout_ms: 0,
            idempotency: Idempotency::DeterministicPure,
            side_effect: SideEffect::None,
            retry_safety: RetrySafety::Safe,
            required_capabilities: Box::new([]),
        },
        ActionContract {
            id: ActionId::new(1),
            name: ActionName::new("test-action")?,
            input_slot_count: 1,
            output_slot_count: 0,
            max_input_bytes: 1024,
            max_output_bytes: 1024,
            timeout_ms: 5000,
            idempotency: Idempotency::DeterministicPure,
            side_effect: SideEffect::None,
            retry_safety: RetrySafety::Safe,
            required_capabilities: Box::new([]),
        },
    ];
    let result = execute_node_full(
        &wf,
        &mut run,
        &mut store,
        n,
        &contracts,
        RetryPolicy::NEVER,
        &mut cs,
        &CapabilitySet::empty(),
        1,
    );
    match result {
        Ok(RuntimeSignal::AwaitingAction(ticket)) => {
            proptest::prop_assert_eq!(ticket.action, ActionId::new(1));
            proptest::prop_assert_eq!(ticket.run, RunId::new(1));
        }
        other => {
            let msg = format!("expected AwaitingAction, got {other:?}");
            return Err(proptest::test_runner::TestCaseError::fail(msg));
        }
    }
    Ok(())
}

#[test]
fn execute_do_with_unknown_contract_returns_error() -> proptest::test_runner::TestCaseResult {
    let node = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::Do {
            action: ActionId::new(99),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    let wf = make_workflow(vec![node, finish_node(1, 1)], 4, &[0])?;
    let mut run = make_run(4, 2)?;
    let mut store = ValueStore::new();
    let mut cs = CollectStates::new();
    let n = match wf.node(StepIdx::ZERO) {
        Some(n) => n,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let contracts: Vec<ActionContract> = vec![ActionContract {
        id: ActionId::new(0),
        name: ActionName::new("test-action")?,
        input_slot_count: 0,
        output_slot_count: 0,
        max_input_bytes: 0,
        max_output_bytes: 0,
        timeout_ms: 0,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    }];
    let result = execute_node_full(
        &wf,
        &mut run,
        &mut store,
        n,
        &contracts,
        RetryPolicy::NEVER,
        &mut cs,
        &CapabilitySet::empty(),
        1,
    );
    match result {
        Err(RuntimeEngineError::Action(vb_core::action::ActionError::UnknownAction { action })) => {
            proptest::prop_assert_eq!(action, ActionId::new(99));
        }
        other => {
            let msg = format!("expected UnknownAction error, got {other:?}");
            return Err(proptest::test_runner::TestCaseError::fail(msg));
        }
    }
    Ok(())
}

#[test]
fn execute_do_taint_violation_for_deterministic_pure_with_secret_input()
-> proptest::test_runner::TestCaseResult {
    let node = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    let wf = make_workflow(vec![node, finish_node(1, 1)], 4, &[0])?;
    let mut run = make_run(4, 2)?;
    proptest::prop_assert_eq!(
        run.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(1), Taint::Secret),
        Ok(())
    );
    let mut store = ValueStore::new();
    let mut cs = CollectStates::new();
    let n = match wf.node(StepIdx::ZERO) {
        Some(n) => n,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let contracts: Vec<ActionContract> = vec![ActionContract {
        id: ActionId::new(0),
        name: ActionName::new("test-action")?,
        input_slot_count: 1,
        output_slot_count: 0,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    }];
    let result = execute_node_full(
        &wf,
        &mut run,
        &mut store,
        n,
        &contracts,
        RetryPolicy::NEVER,
        &mut cs,
        &CapabilitySet::empty(),
        1,
    );
    match result {
        Err(RuntimeEngineError::TaintViolation { step }) => {
            proptest::prop_assert_eq!(step, StepIdx::ZERO);
        }
        other => {
            let msg = format!("expected TaintViolation, got {other:?}");
            return Err(proptest::test_runner::TestCaseError::fail(msg));
        }
    }
    Ok(())
}

#[test]
fn execute_retry_check_never_policy_uninitialized_routes_to_body()
-> proptest::test_runner::TestCaseResult {
    let node0 = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::RetryCheck {
            policy_slot: SlotIdx::new(0),
            body: StepIdx::new(0),
            exhausted: StepIdx::new(1),
        },
        None,
        None,
    );
    let node1 = finish_node(1, 0);
    let wf = make_workflow(vec![node0, node1], 4, &[])?;
    let mut run = make_run(4, 4)?;
    let mut store = ValueStore::new();
    let mut cs = CollectStates::new();
    let n = match wf.node(StepIdx::ZERO) {
        Some(n) => n,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let result = execute_node_full(
        &wf,
        &mut run,
        &mut store,
        n,
        &[],
        RetryPolicy::NEVER,
        &mut cs,
        &CapabilitySet::empty(),
        1,
    );
    proptest::prop_assert_eq!(result, Ok(RuntimeSignal::Continue));
    let pc = run.pc();
    proptest::prop_assert_eq!(pc, StepIdx::new(0), "expected PC routed to body step 0");
    Ok(())
}

#[test]
fn execute_retry_check_never_policy_attempt_one_routes_to_exhausted()
-> proptest::test_runner::TestCaseResult {
    let node0 = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::RetryCheck {
            policy_slot: SlotIdx::new(0),
            body: StepIdx::new(0),
            exhausted: StepIdx::new(1),
        },
        None,
        None,
    );
    let node1 = finish_node(1, 0);
    let wf = make_workflow(vec![node0, node1], 4, &[])?;
    let mut run = make_run(4, 4)?;
    proptest::prop_assert_eq!(run.write_slot(SlotIdx::new(0), SlotValue::I64(1)), Ok(()));
    let mut store = ValueStore::new();
    let mut cs = CollectStates::new();
    let n = match wf.node(StepIdx::ZERO) {
        Some(n) => n,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let result = execute_node_full(
        &wf,
        &mut run,
        &mut store,
        n,
        &[],
        RetryPolicy::NEVER,
        &mut cs,
        &CapabilitySet::empty(),
        1,
    );
    proptest::prop_assert_eq!(result, Ok(RuntimeSignal::Continue));
    let pc = run.pc();
    proptest::prop_assert_eq!(
        pc,
        StepIdx::new(1),
        "expected PC routed to exhausted step 1"
    );
    Ok(())
}

#[test]
fn execute_retry_check_default_policy_routes_to_body() -> proptest::test_runner::TestCaseResult {
    let node0 = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::RetryCheck {
            policy_slot: SlotIdx::new(0),
            body: StepIdx::new(0),
            exhausted: StepIdx::new(1),
        },
        None,
        None,
    );
    let node1 = finish_node(1, 0);
    let wf = make_workflow(vec![node0, node1], 4, &[])?;
    let mut run = make_run(4, 4)?;
    proptest::prop_assert_eq!(run.write_slot(SlotIdx::new(0), SlotValue::I64(1)), Ok(()));
    let mut store = ValueStore::new();
    let mut cs = CollectStates::new();
    let n = match wf.node(StepIdx::ZERO) {
        Some(n) => n,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let result = execute_node_full(
        &wf,
        &mut run,
        &mut store,
        n,
        &[],
        RetryPolicy::DEFAULT,
        &mut cs,
        &CapabilitySet::empty(),
        1,
    );
    proptest::prop_assert_eq!(result, Ok(RuntimeSignal::Continue));
    let pc = run.pc();
    proptest::prop_assert_eq!(pc, StepIdx::new(0), "expected PC routed to body step 0");
    Ok(())
}

#[test]
fn execute_retry_check_default_policy_attempt_three_routes_to_exhausted()
-> proptest::test_runner::TestCaseResult {
    let node0 = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::RetryCheck {
            policy_slot: SlotIdx::new(0),
            body: StepIdx::new(0),
            exhausted: StepIdx::new(1),
        },
        None,
        None,
    );
    let node1 = finish_node(1, 0);
    let wf = make_workflow(vec![node0, node1], 4, &[])?;
    let mut run = make_run(4, 4)?;
    proptest::prop_assert_eq!(run.write_slot(SlotIdx::new(0), SlotValue::I64(3)), Ok(()));
    let mut store = ValueStore::new();
    let mut cs = CollectStates::new();
    let n = match wf.node(StepIdx::ZERO) {
        Some(n) => n,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let result = execute_node_full(
        &wf,
        &mut run,
        &mut store,
        n,
        &[],
        RetryPolicy::DEFAULT,
        &mut cs,
        &CapabilitySet::empty(),
        1,
    );
    proptest::prop_assert_eq!(result, Ok(RuntimeSignal::Continue));
    let pc = run.pc();
    proptest::prop_assert_eq!(
        pc,
        StepIdx::new(1),
        "expected PC routed to exhausted step 1"
    );
    Ok(())
}

#[test]
fn execute_error_handler_routes_to_body_step() -> proptest::test_runner::TestCaseResult {
    let node0 = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::ErrorHandler {
            body: StepIdx::new(1),
            handler: StepIdx::new(2),
            error_slot: None.into(),
        },
        None,
        None,
    );
    let node1 = finish_node(1, 0);
    let node2 = finish_node(2, 0);
    let wf = make_workflow(vec![node0, node1, node2], 4, &[0])?;
    let mut run = make_run(4, 4)?;
    let mut store = ValueStore::new();
    let mut cs = CollectStates::new();
    let n = match wf.node(StepIdx::ZERO) {
        Some(n) => n,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let result = execute_node_full(
        &wf,
        &mut run,
        &mut store,
        n,
        &[],
        RetryPolicy::NEVER,
        &mut cs,
        &CapabilitySet::empty(),
        1,
    );
    proptest::prop_assert_eq!(result, Ok(RuntimeSignal::Continue));
    let pc = run.pc();
    proptest::prop_assert_eq!(pc, StepIdx::new(1), "expected PC routed to body step 1");
    Ok(())
}

#[test]
fn execute_error_handler_with_error_slot_routes_to_body_step()
-> proptest::test_runner::TestCaseResult {
    let node0 = vb_core::workflow::node_with_handler(
        StepIdx::new(0),
        CompiledNodeKind::ErrorHandler {
            body: StepIdx::new(1),
            handler: StepIdx::new(2),
            error_slot: Some(SlotIdx::new(3)).into(),
        },
        None,
        None,
        StepIdx::new(2),
        Some(SlotIdx::new(3)),
    );
    let node1 = finish_node(1, 0);
    let node2 = finish_node(2, 0);
    let wf = make_workflow(vec![node0, node1, node2], 8, &[0])?;
    let mut run = make_run(8, 4)?;
    let mut store = ValueStore::new();
    let mut cs = CollectStates::new();
    let n = match wf.node(StepIdx::ZERO) {
        Some(n) => n,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let result = execute_node_full(
        &wf,
        &mut run,
        &mut store,
        n,
        &[],
        RetryPolicy::NEVER,
        &mut cs,
        &CapabilitySet::empty(),
        1,
    );
    proptest::prop_assert_eq!(result, Ok(RuntimeSignal::Continue));
    let pc = run.pc();
    proptest::prop_assert_eq!(pc, StepIdx::new(1), "expected PC routed to body step 1");
    Ok(())
}

#[test]
fn execute_for_each_start_errors_on_uninitialized_input() -> proptest::test_runner::TestCaseResult {
    let node0 = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::ForEachStart {
            input: SlotIdx::new(5),
            item_slot: SlotIdx::new(6),
            limit: 10.into(),
            body: StepIdx::new(1),
            done: StepIdx::new(2),
        },
        Some(SlotIdx::new(7)),
        None,
    );
    let node1 = finish_node(1, 0);
    let node2 = finish_node(2, 0);
    let wf = make_workflow(vec![node0, node1, node2], 8, &[0, 5])?;
    let mut run = make_run(8, 4)?;
    let mut store = ValueStore::new();
    let mut cs = CollectStates::new();
    let n = match wf.node(StepIdx::ZERO) {
        Some(n) => n,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let result = execute_node_full(
        &wf,
        &mut run,
        &mut store,
        n,
        &[],
        RetryPolicy::NEVER,
        &mut cs,
        &CapabilitySet::empty(),
        1,
    );
    proptest::prop_assert!(
        matches!(
            result,
            Err(RuntimeEngineError::Core(
                vb_core::EngineError::SlotUninitialized { .. }
            ))
        ),
        "expected error for uninitialized input, got {result:?}"
    );
    Ok(())
}

#[test]
fn execute_for_each_join_errors_on_missing_next_step() -> proptest::test_runner::TestCaseResult {
    let node0 = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::ForEachJoin {
            output: SlotIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        None,
    );
    let wf = make_workflow(vec![node0], 4, &[0])?;
    let mut run = make_run(4, 1)?;
    let mut store = ValueStore::new();
    let list_id = match store.insert_list(Vec::<SlotValue>::new().into_boxed_slice()) {
        Ok(id) => id,
        Err(e) => {
            let msg = format!("insert_list failed: {e}");
            return Err(proptest::test_runner::TestCaseError::fail(msg));
        }
    };
    if let Err(e) = run.write_slot(SlotIdx::new(0), SlotValue::List(list_id)) {
        let msg = format!("write_slot failed: {e}");
        return Err(proptest::test_runner::TestCaseError::fail(msg));
    }
    let mut cs = CollectStates::new();
    let n = match wf.node(StepIdx::ZERO) {
        Some(n) => n,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let result = execute_node_full(
        &wf,
        &mut run,
        &mut store,
        n,
        &[],
        RetryPolicy::NEVER,
        &mut cs,
        &CapabilitySet::empty(),
        1,
    );
    proptest::prop_assert!(
        matches!(
            result,
            Err(RuntimeEngineError::Core(
                vb_core::EngineError::MissingNextStep { .. }
            ))
        ),
        "expected error for missing next step, got {result:?}"
    );
    Ok(())
}

#[test]
fn execute_for_each_next_errors_on_uninitialized_iterator() -> proptest::test_runner::TestCaseResult
{
    let node0 = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::ForEachNext {
            iterator_slot: SlotIdx::new(0),
            body: StepIdx::new(1),
            done: StepIdx::new(2),
        },
        Some(SlotIdx::new(3)),
        None,
    );
    let node1 = finish_node(1, 0);
    let node2 = finish_node(2, 0);
    let wf = make_workflow(vec![node0, node1, node2], 4, &[0])?;
    let mut run = make_run(4, 4)?;
    let mut store = ValueStore::new();
    let mut cs = CollectStates::new();
    let n = match wf.node(StepIdx::ZERO) {
        Some(n) => n,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let result = execute_node_full(
        &wf,
        &mut run,
        &mut store,
        n,
        &[],
        RetryPolicy::NEVER,
        &mut cs,
        &CapabilitySet::empty(),
        1,
    );
    proptest::prop_assert!(
        matches!(
            result,
            Err(RuntimeEngineError::Core(
                vb_core::EngineError::SlotUninitialized { .. }
            ))
        ),
        "expected error for uninitialized iterator, got {result:?}"
    );
    Ok(())
}

#[test]
fn execute_together_start_empty_branches_rejected_at_construction()
-> proptest::test_runner::TestCaseResult {
    let node0 = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::TogetherStart {
            branches: Box::from([]),
            join: StepIdx::new(1),
        },
        Some(SlotIdx::new(2)),
        None,
    );
    let node1 = finish_node(1, 0);
    let valid_start = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::TogetherStart {
            branches: Box::from([StepIdx::new(1)]),
            join: StepIdx::new(1),
        },
        Some(SlotIdx::new(2)),
        None,
    );
    let mut parts = make_workflow(vec![valid_start, node1], 4, &[0])?.to_parts();
    if let Some(first) = parts.nodes.first_mut() {
        *first = node0;
    }
    proptest::prop_assert_eq!(
        CompiledWorkflow::try_from_parts(parts),
        Err(vb_core::WorkflowError::SlotFlow(
            vb_core::workflow::SlotFlowError {
                step: StepIdx::ZERO,
                slot: None,
                reason: vb_core::workflow::SlotFlowFailure::InvalidReference
            }
        ))
    );
    Ok(())
}

#[test]
fn execute_together_join_errors_on_missing_next_step() -> proptest::test_runner::TestCaseResult {
    let node0 = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::TogetherJoin {
            branch_count: 2.into(),
            accumulator: SlotIdx::new(1),
        },
        Some(SlotIdx::new(0)),
        None,
    );
    let wf = make_workflow(vec![node0], 4, &[0, 1])?;
    let mut run = make_run(4, 1)?;
    let mut store = ValueStore::new();
    let list_id = match store.insert_list(Vec::<SlotValue>::new().into_boxed_slice()) {
        Ok(id) => id,
        Err(e) => {
            let msg = format!("insert_list failed: {e}");
            return Err(proptest::test_runner::TestCaseError::fail(msg));
        }
    };
    if let Err(e) = run.write_slot(SlotIdx::new(1), SlotValue::List(list_id)) {
        let msg = format!("write accumulator failed: {e}");
        return Err(proptest::test_runner::TestCaseError::fail(msg));
    }
    if let Err(e) = run.write_slot(SlotIdx::new(0), SlotValue::Null) {
        let msg = format!("write output failed: {e}");
        return Err(proptest::test_runner::TestCaseError::fail(msg));
    }
    if let Err(e) = run.add_parallel_in_flight(2) {
        let msg = format!("add_parallel_in_flight failed: {e}");
        return Err(proptest::test_runner::TestCaseError::fail(msg));
    }
    let mut cs = CollectStates::new();
    let n = match wf.node(StepIdx::ZERO) {
        Some(n) => n,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let result = execute_node_full(
        &wf,
        &mut run,
        &mut store,
        n,
        &[],
        RetryPolicy::NEVER,
        &mut cs,
        &CapabilitySet::empty(),
        1,
    );
    proptest::prop_assert!(
        matches!(
            result,
            Err(RuntimeEngineError::Core(
                vb_core::EngineError::MissingNextStep { .. }
            ))
        ),
        "expected error for missing next step, got {result:?}"
    );
    Ok(())
}

#[test]
fn execute_collect_start_errors_on_uninitialized_source() -> proptest::test_runner::TestCaseResult {
    let node0 = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::CollectStart {
            source: SlotIdx::new(5),
            limit: 10.into(),
            page_size: 5,
            body: StepIdx::new(1),
            done: StepIdx::new(2),
        },
        Some(SlotIdx::new(7)),
        None,
    );
    let node1 = finish_node(1, 0);
    let node2 = finish_node(2, 0);
    let wf = make_workflow(vec![node0, node1, node2], 8, &[0, 5])?;
    let mut run = make_run(8, 4)?;
    let mut store = ValueStore::new();
    let mut cs = CollectStates::new();
    let n = match wf.node(StepIdx::ZERO) {
        Some(n) => n,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let result = execute_node_full(
        &wf,
        &mut run,
        &mut store,
        n,
        &[],
        RetryPolicy::NEVER,
        &mut cs,
        &CapabilitySet::empty(),
        1,
    );
    proptest::prop_assert!(
        matches!(
            result,
            Err(RuntimeEngineError::Core(
                vb_core::EngineError::SlotUninitialized { .. }
            ))
        ),
        "expected error for uninitialized source, got {result:?}"
    );
    Ok(())
}

#[test]
fn execute_collect_page_errors_on_uninitialized_collector() -> proptest::test_runner::TestCaseResult
{
    let node0 = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::CollectPage {
            collector_slot: SlotIdx::new(0),
            body: StepIdx::new(1),
            done: StepIdx::new(2),
        },
        None,
        None,
    );
    let node1 = finish_node(1, 0);
    let node2 = finish_node(2, 0);
    let wf = make_workflow(vec![node0, node1, node2], 8, &[0])?;
    let mut run = make_run(8, 4)?;
    let mut store = ValueStore::new();
    let mut cs = CollectStates::new();
    let n = match wf.node(StepIdx::ZERO) {
        Some(n) => n,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let result = execute_node_full(
        &wf,
        &mut run,
        &mut store,
        n,
        &[],
        RetryPolicy::NEVER,
        &mut cs,
        &CapabilitySet::empty(),
        1,
    );
    proptest::prop_assert!(
        matches!(
            result,
            Err(RuntimeEngineError::Core(
                vb_core::EngineError::SlotUninitialized { .. }
            ))
        ),
        "expected error for uninitialized collector, got {result:?}"
    );
    Ok(())
}
