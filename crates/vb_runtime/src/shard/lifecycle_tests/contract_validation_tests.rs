use vb_core::policy::RuntimePolicy;
use vb_core::workflow::CompiledInputSlot;
use vb_core::workflow::InputSlotKind;

fn test_shard() -> Result<Shard, proptest::test_runner::TestCaseError> {
    let config = ShardConfig {
        command_queue_capacity: 64,
        trace_capacity: 64,
        step_budget_per_tick: 4,
        max_active_runs: 8,
        max_open_gates: 1024,
        policy: RuntimePolicy::Relaxed,
    };
    Ok(Shard::new(config)?)
}

fn make_contract(
    id: u16,
    name: &str,
) -> Result<vb_core::action::ActionContract, Box<dyn std::error::Error>> {
    Ok(vb_core::action::ActionContract {
        id: ActionId::new(id),
        name: vb_core::action::ActionName::new(name)?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 1000,
        idempotency: vb_core::action::Idempotency::DeterministicPure,
        side_effect: vb_core::action::SideEffect::None,
        retry_safety: vb_core::action::RetrySafety::Safe,
        required_capabilities: Box::new([]),
    })
}

fn contract_finish(step: StepIdx, result: SlotIdx) -> vb_core::workflow::CompiledNode {
    vb_core::workflow::node(step, CompiledNodeKind::Finish { result }, None, None)
}

fn do_workflow(action_id: u16) -> Result<CompiledWorkflow, Box<dyn std::error::Error>> {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(action_id),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("test-do"),
        digest: WorkflowDigest::from_bytes([1; 32]),
        nodes: Box::from([node, contract_finish(StepIdx::new(1), SlotIdx::ZERO)]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::ZERO,
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    })
    .map_err(|e| format!("workflow must compile: {}", e).into())
}

fn setconst_do_workflow(action_id: u16) -> Result<CompiledWorkflow, Box<dyn std::error::Error>> {
    let set = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let do_node = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Do {
            action: ActionId::new(action_id),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(2)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(1),
        },
        None,
        None,
    );
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("setconst-do"),
        digest: WorkflowDigest::from_bytes([2; 32]),
        nodes: Box::from([set, do_node, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(42)]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    })
    .map_err(|e| format!("workflow must compile: {}", e).into())
}

fn input_slot_do_workflow(action_id: u16) -> Result<CompiledWorkflow, Box<dyn std::error::Error>> {
    let do_node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(action_id),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(1),
        },
        None,
        None,
    );
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("input-do"),
        digest: WorkflowDigest::from_bytes([5; 32]),
        nodes: Box::from([do_node, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([CompiledInputSlot {
            slot: SlotIdx::ZERO,
            kind: InputSlotKind::I64,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    })
    .map_err(|e| format!("workflow must compile: {}", e).into())
}

#[test]
fn validate_contracts_accepts_valid_do_contract() -> proptest::test_runner::TestCaseResult {
    let shard = test_shard()?;
    let workflow = do_workflow(0)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let contract = make_contract(0, "real_action")
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let result = shard.validate_submit_admission_with_contracts(
        RunId::new(1),
        &workflow,
        CapabilitySet::empty(),
        &[contract],
    );
    proptest::prop_assert_eq!(
        &result,
        &Ok(()),
        "valid Do contract must be accepted: {:?}",
        result
    );
    Ok(())
}

#[test]
fn validate_contracts_rejects_fabricated_action_id() -> proptest::test_runner::TestCaseResult {
    let shard = test_shard()?;
    let workflow = do_workflow(0)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let contract = make_contract(999, "not_in_workflow")
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let result = shard.validate_submit_admission_with_contracts(
        RunId::new(1),
        &workflow,
        CapabilitySet::empty(),
        &[contract],
    );
    match result {
        Err(RuntimeError::ContractValidationError { action, error }) => {
            proptest::prop_assert_eq!(action, ActionId::new(999));
            proptest::prop_assert_eq!(error, "contract at index 0 has ID 999 (expected 0)");
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected ContractValidationError, got: {:?}",
                other
            )));
        }
    }
    Ok(())
}

#[test]
fn validate_contracts_rejects_duplicate_action_ids() -> proptest::test_runner::TestCaseResult {
    let shard = test_shard()?;
    let workflow = do_workflow(0)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let contract = make_contract(0, "foo")
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let result = shard.validate_submit_admission_with_contracts(
        RunId::new(1),
        &workflow,
        CapabilitySet::empty(),
        &[contract.clone(), contract.clone()],
    );
    match result {
        Err(RuntimeError::ContractValidationError { action, error }) => {
            proptest::prop_assert_eq!(action, ActionId::new(0));
            proptest::prop_assert_eq!(error, "duplicate action ID");
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected ContractValidationError, got: {:?}",
                other
            )));
        }
    }
    Ok(())
}

#[test]
fn validate_contracts_rejects_missing_capability() -> proptest::test_runner::TestCaseResult {
    let shard = test_shard()?;
    let workflow = do_workflow(0)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let required = vb_core::capability::Capability::new("needed".into(), ActionId::new(0));
    let contract = vb_core::action::ActionContract {
        id: ActionId::new(0),
        name: vb_core::action::ActionName::new("needs_cap")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 1000,
        idempotency: vb_core::action::Idempotency::DeterministicPure,
        side_effect: vb_core::action::SideEffect::None,
        retry_safety: vb_core::action::RetrySafety::Safe,
        required_capabilities: Box::from([required]),
    };
    let result = shard.validate_submit_admission_with_contracts(
        RunId::new(1),
        &workflow,
        CapabilitySet::empty(),
        &[contract],
    );
    match result {
        Err(RuntimeError::AdmissionCapabilityDenied { required, .. }) => {
            proptest::prop_assert_eq!(required.name(), "needed");
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected AdmissionCapabilityDenied, got: {:?}",
                other
            )));
        }
    }
    Ok(())
}

#[test]
fn validate_contracts_accepts_with_capability() -> proptest::test_runner::TestCaseResult {
    let shard = test_shard()?;
    let workflow = do_workflow(0)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let cap = vb_core::capability::Capability::new("needed".into(), ActionId::new(0));
    let caps = CapabilitySet::from_grants(Box::from([cap]));
    let contract = vb_core::action::ActionContract {
        id: ActionId::new(0),
        name: vb_core::action::ActionName::new("needs_cap")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 1000,
        idempotency: vb_core::action::Idempotency::DeterministicPure,
        side_effect: vb_core::action::SideEffect::None,
        retry_safety: vb_core::action::RetrySafety::Safe,
        required_capabilities: Box::from([vb_core::capability::Capability::new(
            "needed".into(),
            ActionId::new(0),
        )]),
    };
    let result =
        shard.validate_submit_admission_with_contracts(RunId::new(1), &workflow, caps, &[contract]);
    proptest::prop_assert_eq!(
        &result,
        &Ok(()),
        "contract with satisfied capability must be accepted: {:?}",
        result
    );
    Ok(())
}

#[test]
fn validate_contracts_rejection_is_non_mutating() -> proptest::test_runner::TestCaseResult {
    let shard = test_shard()?;
    let workflow = do_workflow(0)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let contract = make_contract(999, "not_in_workflow")
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let run = RunId::new(1);
    let result = shard.validate_submit_admission_with_contracts(
        run,
        &workflow,
        CapabilitySet::empty(),
        &[contract],
    );
    proptest::prop_assert_eq!(
        result,
        Err(crate::RuntimeError::ContractValidationError {
            action: ActionId::new(999),
            error: "contract at index 0 has ID 999 (expected 0)".to_string()
        })
    );
    proptest::prop_assert!(
        !shard.run_state_contains(run),
        "rejection must not mutate run state"
    );
    Ok(())
}

#[test]
fn validate_contracts_accepts_reused_action_ids() -> proptest::test_runner::TestCaseResult {
    let node1 = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    let node2 = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::new(1),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(2)),
    );
    let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("reused"),
        digest: WorkflowDigest::from_bytes([3; 32]),
        nodes: Box::from([
            node1,
            node2,
            contract_finish(StepIdx::new(2), SlotIdx::new(1)),
        ]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::ZERO,
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    })?;

    let shard = test_shard()?;
    let contract = make_contract(0, "reused")
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let result = shard.validate_submit_admission_with_contracts(
        RunId::new(1),
        &workflow,
        CapabilitySet::empty(),
        &[contract],
    );
    proptest::prop_assert_eq!(
        &result,
        &Ok(()),
        "reused action IDs must be accepted: {:?}",
        result
    );
    Ok(())
}

#[test]
fn validate_contracts_rejects_empty_action_name() -> proptest::test_runner::TestCaseResult {
    let shard = test_shard()?;
    let workflow = do_workflow(0)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let empty_bytes = b"\x00\x00";
    let empty_name: vb_core::action::ActionName = postcard::from_bytes(empty_bytes)?;
    let contract = vb_core::action::ActionContract {
        id: ActionId::new(0),
        name: empty_name,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 1000,
        idempotency: vb_core::action::Idempotency::DeterministicPure,
        side_effect: vb_core::action::SideEffect::None,
        retry_safety: vb_core::action::RetrySafety::Safe,
        required_capabilities: Box::new([]),
    };
    let result = shard.validate_submit_admission_with_contracts(
        RunId::new(1),
        &workflow,
        CapabilitySet::empty(),
        &[contract],
    );
    match result {
        Err(RuntimeError::ContractValidationError { action, error }) => {
            proptest::prop_assert_eq!(action, ActionId::new(0));
            proptest::prop_assert_eq!(error, "action name is empty");
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected ContractValidationError, got: {:?}",
                other
            )));
        }
    }
    Ok(())
}

#[test]
fn validate_contracts_accepts_multiple_distinct_action_ids() -> proptest::test_runner::TestCaseResult
{
    let node1 = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    let node2 = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Do {
            action: ActionId::new(1),
            input: SlotIdx::new(1),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(2)),
    );
    let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("multi-action"),
        digest: WorkflowDigest::from_bytes([4; 32]),
        nodes: Box::from([
            node1,
            node2,
            contract_finish(StepIdx::new(2), SlotIdx::new(1)),
        ]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::ZERO,
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    })?;

    let shard = test_shard()?;
    let contract0 = make_contract(0, "first")
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let contract1 = make_contract(1, "second")
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let result = shard.validate_submit_admission_with_contracts(
        RunId::new(1),
        &workflow,
        CapabilitySet::empty(),
        &[contract0, contract1],
    );
    proptest::prop_assert_eq!(
        &result,
        &Ok(()),
        "multiple distinct action IDs must be accepted: {:?}",
        result
    );
    Ok(())
}

#[test]
fn validate_contracts_rejects_missing_referenced_action() -> proptest::test_runner::TestCaseResult {
    let shard = test_shard()?;
    let workflow = do_workflow(10)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let contract = make_contract(0, "only_action")
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let result = shard.validate_submit_admission_with_contracts(
        RunId::new(1),
        &workflow,
        CapabilitySet::empty(),
        &[contract],
    );
    match result {
        Err(RuntimeError::ContractValidationError { action, error }) => {
            proptest::prop_assert_eq!(action, ActionId::new(10));
            proptest::prop_assert_eq!(error, "no contract for workflow Do action");
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected ContractValidationError, got: {:?}",
                other
            )));
        }
    }
    Ok(())
}

#[test]
fn validate_contracts_accepts_unused_dense_entries() -> proptest::test_runner::TestCaseResult {
    let shard = test_shard()?;
    let workflow = do_workflow(0)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let contract0 = make_contract(0, "used")
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let contract1 = make_contract(1, "unused1")
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let contract2 = make_contract(2, "unused2")
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let result = shard.validate_submit_admission_with_contracts(
        RunId::new(1),
        &workflow,
        CapabilitySet::empty(),
        &[contract0, contract1, contract2],
    );
    proptest::prop_assert_eq!(
        &result,
        &Ok(()),
        "unused dense entries must be accepted: {:?}",
        result
    );
    Ok(())
}

#[test]
fn validate_contracts_rejects_sparse_registry() -> proptest::test_runner::TestCaseResult {
    let shard = test_shard()?;
    let workflow = do_workflow(0)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let contract0 = make_contract(0, "ok")
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let contract2 = make_contract(2, "sparse")
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let result = shard.validate_submit_admission_with_contracts(
        RunId::new(1),
        &workflow,
        CapabilitySet::empty(),
        &[contract0, contract2],
    );
    match result {
        Err(RuntimeError::ContractValidationError { action, error }) => {
            proptest::prop_assert_eq!(action, ActionId::new(2));
            proptest::prop_assert_eq!(error, "contract at index 1 has ID 2 (expected 1)");
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected ContractValidationError, got: {:?}",
                other
            )));
        }
    }
    Ok(())
}

#[test]
fn validate_contracts_duplicate_precedes_index_mismatch() -> proptest::test_runner::TestCaseResult {
    let shard = test_shard()?;
    let workflow = do_workflow(0)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let contract_a = make_contract(3, "dup")
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let contract_b = make_contract(3, "dup2")
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let result = shard.validate_submit_admission_with_contracts(
        RunId::new(1),
        &workflow,
        CapabilitySet::empty(),
        &[contract_a, contract_b],
    );
    match result {
        Err(RuntimeError::ContractValidationError { action, error }) => {
            proptest::prop_assert_eq!(action, ActionId::new(3));
            proptest::prop_assert_eq!(error, "duplicate action ID");
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected duplicate error, got: {:?}",
                other
            )));
        }
    }
    Ok(())
}

#[test]
fn shard_boundary_validates_fabricated_id_before_admission() -> proptest::test_runner::TestCaseResult
{
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let mut shard = Shard::new_with_journal(
        ShardConfig {
            command_queue_capacity: 64,
            trace_capacity: 64,
            step_budget_per_tick: 4,
            max_active_runs: 8,
            max_open_gates: 1024,
            policy: RuntimePolicy::Relaxed,
        },
        journal.clone(),
    )?;
    let workflow = do_workflow(0)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let run = RunId::new(100);
    let contract = make_contract(999, "fabricated")
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let action_contracts: Box<[vb_core::action::ActionContract]> = Box::from([contract]);

    let snapshot = journal.snapshot()?;
    shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
        inputs: Box::from([(vb_core::SlotIdx::ZERO, vb_core::SlotValue::I64(0))]),
        run,
        workflow,
        caps: CapabilitySet::empty(),
        action_contracts,
    })?;
    let tick_result = shard.tick();
    match tick_result {
        Err(RuntimeError::ContractValidationError { action, error }) => {
            proptest::prop_assert_eq!(action, ActionId::new(999));
            proptest::prop_assert_eq!(error, "contract at index 0 has ID 999 (expected 0)");
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected Err(ContractValidationError), got: {:?}",
                other
            )));
        }
    }
    proptest::prop_assert!(!shard.run_state_contains(run), "run must not be admitted");
    proptest::prop_assert!(
        !shard.terminal_runs_contains(run),
        "run must not be terminal"
    );
    let after = journal.snapshot()?;
    proptest::prop_assert_eq!(
        snapshot,
        after,
        "journal must be unchanged after validation failure"
    );
    Ok(())
}

#[test]
fn shard_boundary_validates_fabricated_id_with_inputs_before_admission()
-> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let mut shard = Shard::new_with_journal(
        ShardConfig {
            command_queue_capacity: 64,
            trace_capacity: 64,
            step_budget_per_tick: 4,
            max_active_runs: 8,
            max_open_gates: 1024,
            policy: RuntimePolicy::Relaxed,
        },
        journal.clone(),
    )?;
    let workflow = do_workflow(0)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let run = RunId::new(102);
    let contract = make_contract(777, "fabricated")
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let action_contracts: Box<[vb_core::action::ActionContract]> = Box::from([contract]);
    let inputs: Box<[(SlotIdx, SlotValue)]> = Box::from([(SlotIdx::ZERO, SlotValue::I64(7))]);

    let snapshot = journal.snapshot()?;
    shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
        run,
        workflow,
        inputs,
        caps: CapabilitySet::empty(),
        action_contracts,
    })?;
    let tick_result = shard.tick();
    match tick_result {
        Err(RuntimeError::ContractValidationError { action, error }) => {
            proptest::prop_assert_eq!(action, ActionId::new(777));
            proptest::prop_assert_eq!(error, "contract at index 0 has ID 777 (expected 0)");
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected Err(ContractValidationError), got: {:?}",
                other
            )));
        }
    }
    proptest::prop_assert!(!shard.run_state_contains(run), "run must not be admitted");
    proptest::prop_assert!(
        !shard.terminal_runs_contains(run),
        "run must not be terminal"
    );
    let after = journal.snapshot()?;
    proptest::prop_assert_eq!(
        snapshot,
        after,
        "journal must be unchanged after validation failure"
    );
    Ok(())
}

#[test]
fn shard_boundary_accepts_valid_contract_and_executes_do() -> proptest::test_runner::TestCaseResult
{
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let mut shard = Shard::new_with_journal(
        ShardConfig {
            command_queue_capacity: 64,
            trace_capacity: 64,
            step_budget_per_tick: 4,
            max_active_runs: 8,
            max_open_gates: 1024,
            policy: RuntimePolicy::Relaxed,
        },
        journal.clone(),
    )?;
    let workflow = setconst_do_workflow(0)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let run = RunId::new(101);
    let contract = make_contract(0, "valid_action")
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let action_contracts: Box<[vb_core::action::ActionContract]> = Box::from([contract]);

    shard.enqueue(ShardCommand::SubmitWithContracts {
        run,
        workflow,
        caps: CapabilitySet::empty(),
        action_contracts,
    })?;

    let tick1 = shard.tick()?;
    proptest::prop_assert!(tick1, "first tick should make progress");

    let ticket = shard.pending_action_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("Do action must be scheduled after tick")
    })?;
    proptest::prop_assert_eq!(ticket.run, run);
    proptest::prop_assert_eq!(ticket.step, StepIdx::new(1));
    proptest::prop_assert_eq!(ticket.action, ActionId::new(0));
    proptest::prop_assert_eq!(ticket.attempt, 1, "first attempt must be 1");
    let run_state = shard.run_state_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("run state must exist after tick")
    })?;
    proptest::prop_assert_eq!(
        run_state.frame.read_slot(SlotIdx::ZERO)?,
        &SlotValue::I64(42),
        "Do input slot must hold the SetConst value 42"
    );
    proptest::prop_assert_eq!(
        run_state.frame.read_taint(SlotIdx::ZERO)?,
        vb_core::value::Taint::Clean,
        "Do input slot must be Clean-tainted"
    );

    let output = ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value: SlotValue::I64(100),
        taint: vb_core::value::Taint::Clean,
        encoded_len: 3,
    };
    shard.enqueue(ShardCommand::ActionCompleted { ticket, output })?;

    let tick2 = shard.tick()?;
    proptest::prop_assert!(tick2, "tick after completion should make progress");

    proptest::prop_assert!(shard.terminal_runs_contains(run), "run must be terminal");
    proptest::prop_assert!(
        !shard.run_state_contains(run),
        "run must be removed from active state"
    );

    let events = journal.snapshot()?;
    let run_finished: Vec<_> = events
        .iter()
        .filter(|e| matches!(e, crate::journal::RuntimeJournalEvent::RunFinished { .. }))
        .collect();
    proptest::prop_assert_eq!(
        run_finished.len(),
        1,
        "exactly one RunFinished journal event expected"
    );
    proptest::prop_assert!(
        matches!(run_finished.first(),
        Some(crate::journal::RuntimeJournalEvent::RunFinished { run: r, result, attempt: 1})
            if *r == run && *result == SlotIdx::new(1)),
        "assertion failed: {}",
        stringify!(matches!(run_finished.first(),
        Some(crate::journal::RuntimeJournalEvent::RunFinished { run: r, result, attempt: 1})
            if *r == run && *result == SlotIdx::new(1)))
    );

    let run_failed: Vec<_> = events
        .iter()
        .filter(|e| matches!(e, crate::journal::RuntimeJournalEvent::RunFailed { .. }))
        .collect();
    proptest::prop_assert_eq!(run_failed.len(), 0, "no RunFailed journal events expected");

    let completed: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            crate::journal::RuntimeJournalEvent::ActionCompletedEnvelope {
                ticket,
                output,
                value,
                ..
            } => Some((*ticket, *output, value.clone())),
            _ => None,
        })
        .collect();
    proptest::prop_assert_eq!(
        completed.len(),
        1,
        "exactly one ActionCompletedEnvelope expected"
    );
    if let Some((env_ticket, env_output, env_value)) = completed.first() {
        proptest::prop_assert_eq!(*env_ticket, ticket);
        proptest::prop_assert_eq!(*env_output, SlotIdx::new(1));
        let expected_value = postcard::to_allocvec(&SlotValue::I64(100))?;
        proptest::prop_assert_eq!(
            env_value,
            &expected_value,
            "ActionCompletedEnvelope value must be 100"
        );
    }

    Ok(())
}

#[test]
fn shard_boundary_accepts_valid_contract_with_seeded_input() -> proptest::test_runner::TestCaseResult
{
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let mut shard = Shard::new_with_journal(
        ShardConfig {
            command_queue_capacity: 64,
            trace_capacity: 64,
            step_budget_per_tick: 4,
            max_active_runs: 8,
            max_open_gates: 1024,
            policy: RuntimePolicy::Relaxed,
        },
        journal.clone(),
    )?;
    let workflow = input_slot_do_workflow(0)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let run = RunId::new(103);
    let inputs: Box<[(SlotIdx, SlotValue)]> = Box::from([(SlotIdx::ZERO, SlotValue::I64(55))]);
    let contract = make_contract(0, "valid_action")
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let action_contracts: Box<[vb_core::action::ActionContract]> = Box::from([contract]);

    shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
        run,
        workflow,
        inputs,
        caps: CapabilitySet::empty(),
        action_contracts,
    })?;

    let tick1 = shard.tick()?;
    proptest::prop_assert!(tick1, "first tick should make progress");

    let ticket = shard.pending_action_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail(
            "Do action must be scheduled after tick with seeded input",
        )
    })?;
    proptest::prop_assert_eq!(ticket.run, run);
    proptest::prop_assert_eq!(ticket.step, StepIdx::ZERO);
    proptest::prop_assert_eq!(ticket.action, ActionId::new(0));
    proptest::prop_assert_eq!(ticket.attempt, 1, "first attempt must be 1");
    let run_state = shard.run_state_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("run state must exist after tick")
    })?;
    proptest::prop_assert_eq!(
        run_state.frame.read_slot(SlotIdx::ZERO)?,
        &SlotValue::I64(55),
        "Do input slot must hold the seeded value 55"
    );
    proptest::prop_assert_eq!(
        run_state.frame.read_taint(SlotIdx::ZERO)?,
        vb_core::value::Taint::Clean,
        "Do input slot must be Clean-tainted"
    );

    let output = ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value: SlotValue::I64(200),
        taint: vb_core::value::Taint::Clean,
        encoded_len: 3,
    };
    shard.enqueue(ShardCommand::ActionCompleted { ticket, output })?;

    let tick2 = shard.tick()?;
    proptest::prop_assert!(tick2, "tick after completion should make progress");
    proptest::prop_assert!(shard.terminal_runs_contains(run), "run must be terminal");

    let events = journal.snapshot()?;
    let run_finished: Vec<_> = events
        .iter()
        .filter(|e| matches!(e, crate::journal::RuntimeJournalEvent::RunFinished { .. }))
        .collect();
    proptest::prop_assert_eq!(
        run_finished.len(),
        1,
        "exactly one RunFinished journal event expected"
    );
    proptest::prop_assert!(
        matches!(run_finished.first(),
        Some(crate::journal::RuntimeJournalEvent::RunFinished { run: r, result, attempt: 1})
            if *r == run && *result == SlotIdx::new(1)),
        "assertion failed: {}",
        stringify!(matches!(run_finished.first(),
        Some(crate::journal::RuntimeJournalEvent::RunFinished { run: r, result, attempt: 1})
            if *r == run && *result == SlotIdx::new(1)))
    );

    let run_failed: Vec<_> = events
        .iter()
        .filter(|e| matches!(e, crate::journal::RuntimeJournalEvent::RunFailed { .. }))
        .collect();
    proptest::prop_assert_eq!(run_failed.len(), 0, "no RunFailed journal events expected");

    let completed: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            crate::journal::RuntimeJournalEvent::ActionCompletedEnvelope {
                ticket,
                output,
                value,
                ..
            } => Some((*ticket, *output, value.clone())),
            _ => None,
        })
        .collect();
    proptest::prop_assert_eq!(
        completed.len(),
        1,
        "exactly one ActionCompletedEnvelope expected"
    );
    if let Some((env_ticket, env_output, env_value)) = completed.first() {
        proptest::prop_assert_eq!(*env_ticket, ticket);
        proptest::prop_assert_eq!(*env_output, SlotIdx::new(1));
        let expected_value = postcard::to_allocvec(&SlotValue::I64(200))?;
        proptest::prop_assert_eq!(
            env_value,
            &expected_value,
            "ActionCompletedEnvelope value must be 200"
        );
    }

    Ok(())
}
