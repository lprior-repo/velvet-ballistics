use vb_core::action::{ActionContract, Idempotency, RetrySafety, SideEffect};

use crate::shard::lifecycle::MAX_ACTION_OUTPUT_BYTES;

fn single_do_workflow() -> Result<CompiledWorkflow, String> {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::ZERO),
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("action_output_policy"),
        digest: WorkflowDigest::from_bytes([0xA0; 32]),
        nodes: Box::from([node]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 1,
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
    CompiledWorkflow::try_from_parts(parts)
        .map_err(|error| format!("action output policy fixture must compile: {error:?}"))
}

fn do_then_finish_workflow() -> Result<CompiledWorkflow, String> {
    let do_node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let finish_node = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("do_then_finish"),
        digest: WorkflowDigest::from_bytes([0xA1; 32]),
        nodes: Box::from([do_node, finish_node]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 1,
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
    CompiledWorkflow::try_from_parts(parts)
        .map_err(|error| format!("do_then_finish fixture must compile: {error:?}"))
}

fn test_action_contract(
    max_output_bytes: u32,
) -> Result<ActionContract, proptest::test_runner::TestCaseError> {
    Ok(ActionContract {
        id: ActionId::new(0),
        name: vb_core::action::ActionName::new("policy-test")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::from([]),
    })
}

fn encoded_byte_len(value: &SlotValue) -> Result<u32, proptest::test_runner::TestCaseError> {
    let bytes = postcard::to_allocvec(value)?;
    Ok(u32::try_from(bytes.len())?)
}

#[test]
fn test_action_output_oversize_rejected() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let wf = single_do_workflow().map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(60_001);
    let contract = test_action_contract(1)?;
    let contracts: Box<[ActionContract]> = Box::from([contract]);
    let inputs: Box<[(SlotIdx, SlotValue)]> = Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf,
            inputs,
            caps: CapabilitySet::empty(),
            action_contracts: contracts,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.active_run_count(),
        1,
        "Do step must suspend with one active run"
    );
    let counters_before = shard.counters().snapshot();
    let oversized = SlotValue::I64(7);
    let declared_len = encoded_byte_len(&oversized)?;
    let output = ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value: oversized,
        taint: Taint::Clean,
        encoded_len: declared_len,
    };
    let ticket = ActionTicket {
        run,
        step: StepIdx::ZERO,
        seq: vb_core::ids::SeqNo::ZERO,
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: vb_core::action::compute_step_action_key(
            run,
            1,
            StepIdx::ZERO,
            vb_core::ids::SeqNo::ZERO,
            ActionId::new(0),
        ),
        capacity: 1,
        fencing_token: 0,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted { ticket, output }),
        Ok(())
    );
    let result = shard.tick();
    let err = result.err().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("oversize completion must be rejected")
    })?;
    let expected = RuntimeError::ActionOutputTooLarge { size: 2, max: 1 };
    proptest::prop_assert_eq!(err, expected, "oversize must surface ActionOutputTooLarge");
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters_before);
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    Ok(())
}

#[test]
fn test_action_output_taint_mismatch_rejected() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let wf = single_do_workflow().map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(60_002);
    let contract = test_action_contract(1024)?;
    let contracts: Box<[ActionContract]> = Box::from([contract]);
    let inputs: Box<[(SlotIdx, SlotValue)]> = Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf,
            inputs,
            caps: CapabilitySet::empty(),
            action_contracts: contracts,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    {
        let Some(state) = shard.run_state_get_mut(run) else {
            return Err(proptest::test_runner::TestCaseError::fail(
                "run must remain active after submit",
            ));
        };
        state
            .frame
            .write_taint(SlotIdx::ZERO, Taint::Secret)
            .map_err(|e| {
                proptest::test_runner::TestCaseError::fail(format!("write_taint failed: {e:?}"))
            })?;
    }
    let counters_before = shard.counters().snapshot();
    let value = SlotValue::I64(7);
    let declared_len = encoded_byte_len(&value)?;
    let output = ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value,
        taint: Taint::Clean,
        encoded_len: declared_len,
    };
    let ticket = ActionTicket {
        run,
        step: StepIdx::ZERO,
        seq: vb_core::ids::SeqNo::ZERO,
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: vb_core::action::compute_step_action_key(
            run,
            1,
            StepIdx::ZERO,
            vb_core::ids::SeqNo::ZERO,
            ActionId::new(0),
        ),
        capacity: 1,
        fencing_token: 0,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted { ticket, output }),
        Ok(())
    );
    let result = shard.tick();
    let err = result.err().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("taint downgrade must be rejected")
    })?;
    let expected = RuntimeError::ActionTaintDowngrade {
        required: Taint::Secret,
        supplied: Taint::Clean,
    };
    proptest::prop_assert_eq!(
        err,
        expected,
        "taint downgrade must surface ActionTaintDowngrade"
    );
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters_before);
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    Ok(())
}

#[test]
fn test_action_output_within_limits_accepted() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let wf = do_then_finish_workflow().map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(60_003);
    let contract = test_action_contract(1024)?;
    let contracts: Box<[ActionContract]> = Box::from([contract]);
    let inputs: Box<[(SlotIdx, SlotValue)]> = Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf,
            inputs,
            caps: CapabilitySet::empty(),
            action_contracts: contracts,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.active_run_count(),
        1,
        "Do step must suspend with one active run"
    );
    let value = SlotValue::I64(7);
    let declared_len = encoded_byte_len(&value)?;
    let output = ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value,
        taint: Taint::Clean,
        encoded_len: declared_len,
    };
    let ticket = ActionTicket {
        run,
        step: StepIdx::ZERO,
        seq: vb_core::ids::SeqNo::ZERO,
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: vb_core::action::compute_step_action_key(
            run,
            1,
            StepIdx::ZERO,
            vb_core::ids::SeqNo::ZERO,
            ActionId::new(0),
        ),
        capacity: 1,
        fencing_token: 0,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted { ticket, output }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let counters = shard.counters().snapshot();
    proptest::prop_assert_eq!(counters.runs_submitted, 1);
    proptest::prop_assert_eq!(counters.runs_completed, 1);
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    proptest::prop_assert_eq!(MAX_ACTION_OUTPUT_BYTES, 64 * 1024);
    Ok(())
}
