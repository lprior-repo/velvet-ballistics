use vb_core::action::{ActionContract, Idempotency, RetrySafety, SideEffect};

use crate::shard::lifecycle::MAX_ACTION_OUTPUT_BYTES;

fn single_do_workflow() -> Result<CompiledWorkflow, String> {
    let node = vb_core::workflow::node(StepIdx::ZERO, CompiledNodeKind::Do { action: ActionId::new(0), input: SlotIdx::ZERO, }, Some(SlotIdx::ZERO), None);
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
    let do_node = vb_core::workflow::node(StepIdx::ZERO, CompiledNodeKind::Do { action: ActionId::new(0), input: SlotIdx::ZERO, }, Some(SlotIdx::ZERO), Some(StepIdx::new(1)));
    let finish_node = vb_core::workflow::node(StepIdx::new(1), CompiledNodeKind::Finish { result: SlotIdx::ZERO, }, None, None);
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

fn test_action_contract(max_output_bytes: u32) -> ActionContract {
    ActionContract {
        id: ActionId::new(0),
        name: vb_core::action::ActionName::new("policy-test")
            .expect("policy-test name is a valid ActionName"),
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::from([]),
    }
}

fn encoded_byte_len(value: &SlotValue) -> u32 {
    let bytes = postcard::to_allocvec(value).expect("postcard encoding is total");
    u32::try_from(bytes.len()).expect("encoded length fits in u32 for the test corpus")
}

#[test]
fn test_action_output_oversize_rejected() -> Result<(), String> {
    let mut shard = Shard::new(small_config()).expect("valid test configuration");
    let wf = single_do_workflow()?;
    let run = RunId::new(60_001);
    let contract = test_action_contract(1);
    let contracts: Box<[ActionContract]> = Box::from([contract]);
    let inputs: Box<[(SlotIdx, SlotValue)]> = Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]);
    assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf,
            inputs,
            caps: CapabilitySet::empty(),
            action_contracts: contracts,
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));
    assert_eq!(
        shard.active_run_count(),
        1,
        "Do step must suspend with one active run"
    );
    let counters_before = shard.counters().snapshot();
    let oversized = SlotValue::I64(7);
    let declared_len = encoded_byte_len(&oversized);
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
        idempotency_key: vb_core::action::compute_action_idempotency_key(
            run,
            1,
            vb_core::ids::SeqNo::ZERO,
            ActionId::new(0),
        ),
        capacity: 1,
     fencing_token: 0, };
    assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted { ticket, output }),
        Ok(())
    );
    let result = shard.tick();
    let err = result.expect_err("oversize completion must be rejected");
    let expected = RuntimeError::ActionOutputTooLarge { size: 2, max: 1 };
    assert_eq!(err, expected, "oversize must surface ActionOutputTooLarge");
    assert_eq!(shard.counters().snapshot(), counters_before);
    assert_eq!(shard.active_run_count(), 1);
    Ok(())
}

#[test]
fn test_action_output_taint_mismatch_rejected() -> Result<(), String> {
    let mut shard = Shard::new(small_config()).expect("valid test configuration");
    let wf = single_do_workflow()?;
    let run = RunId::new(60_002);
    let contract = test_action_contract(1024);
    let contracts: Box<[ActionContract]> = Box::from([contract]);
    let inputs: Box<[(SlotIdx, SlotValue)]> = Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]);
    assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf,
            inputs,
            caps: CapabilitySet::empty(),
            action_contracts: contracts,
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));
    {
        let Some(state) = shard.run_state_get_mut(run) else {
            return Err("run must remain active after submit".to_string());
        };
        state
            .frame
            .write_taint(SlotIdx::ZERO, Taint::Secret)
            .map_err(|e| format!("write_taint failed: {e:?}"))?;
    }
    let counters_before = shard.counters().snapshot();
    let value = SlotValue::I64(7);
    let declared_len = encoded_byte_len(&value);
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
        idempotency_key: vb_core::action::compute_action_idempotency_key(
            run,
            1,
            vb_core::ids::SeqNo::ZERO,
            ActionId::new(0),
        ),
        capacity: 1,
     fencing_token: 0, };
    assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted { ticket, output }),
        Ok(())
    );
    let result = shard.tick();
    let err = result.expect_err("taint downgrade must be rejected");
    let expected = RuntimeError::ActionTaintDowngrade {
        required: Taint::Secret,
        supplied: Taint::Clean,
    };
    assert_eq!(
        err, expected,
        "taint downgrade must surface ActionTaintDowngrade"
    );
    assert_eq!(shard.counters().snapshot(), counters_before);
    assert_eq!(shard.active_run_count(), 1);
    Ok(())
}

#[test]
fn test_action_output_within_limits_accepted() -> Result<(), String> {
    let mut shard = Shard::new(small_config()).expect("valid test configuration");
    let wf = do_then_finish_workflow()?;
    let run = RunId::new(60_003);
    let contract = test_action_contract(1024);
    let contracts: Box<[ActionContract]> = Box::from([contract]);
    let inputs: Box<[(SlotIdx, SlotValue)]> = Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]);
    assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf,
            inputs,
            caps: CapabilitySet::empty(),
            action_contracts: contracts,
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));
    assert_eq!(
        shard.active_run_count(),
        1,
        "Do step must suspend with one active run"
    );
    let value = SlotValue::I64(7);
    let declared_len = encoded_byte_len(&value);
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
        idempotency_key: vb_core::action::compute_action_idempotency_key(
            run,
            1,
            vb_core::ids::SeqNo::ZERO,
            ActionId::new(0),
        ),
        capacity: 1,
     fencing_token: 0, };
    assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted { ticket, output }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));
    let counters = shard.counters().snapshot();
    assert_eq!(counters.runs_submitted, 1);
    assert_eq!(counters.runs_completed, 1);
    assert_eq!(shard.active_run_count(), 0);
    assert_eq!(MAX_ACTION_OUTPUT_BYTES, 64 * 1024);
    Ok(())
}
