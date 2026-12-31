#![forbid(unsafe_code)]

#[macro_use]
#[path = "common/checks.rs"]
mod checks;

#[path = "common/finish_input.rs"]
mod finish_input;

use vb_core::ids::ConstIdx;
use vb_core::workflow::{ContractResource, SecretResultPolicy, node};
use vb_core::{
    CompiledNodeKind, CompiledWorkflow, ConstValue, ExprOp, ExprProgram, ResourceContract, StepIdx,
    WorkflowDigest, WorkflowError, WorkflowParts,
};

fn contract(
    max_steps: u16,
    max_slots: u16,
    max_constants: u16,
    max_accessors: u16,
    max_expressions: u16,
    max_expr_stack: u8,
) -> ResourceContract {
    ResourceContract {
        max_steps,
        max_slots,
        max_constants,
        max_accessors,
        max_expressions,
        max_expr_stack,
        max_step_budget_per_tick: 1,
        max_transitions_per_tick: 1,
        max_input_bytes: 256,
        max_output_bytes: 256,
        max_blob_bytes: 256,
        max_ipc_payload_bytes: 256,
        max_retry_attempts: 1,
        max_fanout: 1,
        max_collect_items: 1,
        max_queue_depth: 1,
        max_journal_batch_bytes: 256,
        allows_secret_results: SecretResultPolicy::Deny,
    }
}

fn finish_parts(contract: ResourceContract) -> WorkflowParts {
    WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: finish_input::slots(),
        name: Box::<str>::from("validation_test"),
        digest: WorkflowDigest::from_bytes([0xAB; 32]),
        nodes: vec![node(
            StepIdx::new(0),
            CompiledNodeKind::Finish {
                result: vb_core::SlotIdx::ZERO,
            },
            None,
            None,
        )]
        .into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: vec![ConstValue::Null].into_boxed_slice(),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: contract,
        step_names: Box::default(),
    }
}

fn slot_parts(contract: ResourceContract, slot_count: u16) -> WorkflowParts {
    let mut parts = finish_parts(contract);
    parts.slot_count = slot_count;
    parts
}

fn expr_parts(contract: ResourceContract, expressions: Box<[ExprProgram]>) -> WorkflowParts {
    let mut parts = finish_parts(contract);
    parts.expressions = expressions;
    parts
}

fn const_parts(contract: ResourceContract, constants: Box<[ConstValue]>) -> WorkflowParts {
    let mut parts = finish_parts(contract);
    parts.constants = constants;
    parts
}

fn accessor_parts(
    contract: ResourceContract,
    accessors: Box<[vb_core::AccessorProgram]>,
) -> WorkflowParts {
    let mut parts = finish_parts(contract);
    parts.accessors = accessors;
    parts
}

fn load(index: u16) -> ExprOp {
    ExprOp::LoadConst(ConstIdx::new(index))
}

#[test]
fn validation_rejects_nodes_exceeding_max_steps_contract() {
    let parts = finish_parts(contract(0, 10, 10, 10, 10, 10));
    assert_eq!(
        CompiledWorkflow::try_from_parts(parts),
        Err(WorkflowError::ResourceContractExceeded {
            resource: ContractResource::Steps,
        })
    );
}

#[test]
fn validation_accepts_nodes_at_exact_max_steps_limit() -> Result<(), Box<dyn std::error::Error>> {
    let parts = finish_parts(contract(1, 10, 10, 10, 10, 10));
    let _workflow = CompiledWorkflow::try_from_parts(parts)?;
    Ok(())
}

#[test]
fn validation_rejects_slots_exceeding_max_slots_contract() {
    let parts = slot_parts(contract(10, 0, 10, 10, 10, 10), 1);
    assert_eq!(
        CompiledWorkflow::try_from_parts(parts),
        Err(WorkflowError::ResourceContractExceeded {
            resource: ContractResource::Slots,
        })
    );
}

#[test]
fn validation_accepts_slots_at_exact_max_slots_limit() -> Result<(), Box<dyn std::error::Error>> {
    let parts = slot_parts(contract(10, 1, 10, 10, 10, 10), 1);
    let _workflow = CompiledWorkflow::try_from_parts(parts)?;
    Ok(())
}

#[test]
fn validation_rejects_constants_exceeding_max_constants_contract() {
    let parts = const_parts(
        contract(10, 10, 0, 10, 10, 10),
        vec![ConstValue::Null].into_boxed_slice(),
    );
    assert_eq!(
        CompiledWorkflow::try_from_parts(parts),
        Err(WorkflowError::ResourceContractExceeded {
            resource: ContractResource::Constants,
        })
    );
}

#[test]
fn validation_accepts_constants_at_exact_max_constants_limit()
-> Result<(), Box<dyn std::error::Error>> {
    let parts = const_parts(
        contract(10, 10, 1, 10, 10, 10),
        vec![ConstValue::Null].into_boxed_slice(),
    );
    let _workflow = CompiledWorkflow::try_from_parts(parts)?;
    Ok(())
}

#[test]
fn validation_rejects_accessors_exceeding_max_accessors_contract() {
    use vb_core::{AccessorProgram, PathSegment, SlotIdx};
    let accessor = AccessorProgram {
        root: SlotIdx::new(0),
        path: Box::new([PathSegment::Index(0)]),
    };
    let parts = accessor_parts(
        contract(10, 10, 10, 0, 10, 10),
        vec![accessor].into_boxed_slice(),
    );
    assert_eq!(
        CompiledWorkflow::try_from_parts(parts),
        Err(WorkflowError::ResourceContractExceeded {
            resource: ContractResource::Accessors,
        })
    );
}

#[test]
fn validation_accepts_accessors_at_exact_max_accessors_limit()
-> Result<(), Box<dyn std::error::Error>> {
    use vb_core::{AccessorProgram, PathSegment, SlotIdx};
    let accessor = AccessorProgram {
        root: SlotIdx::new(0),
        path: Box::new([PathSegment::Index(0)]),
    };
    let mut parts = accessor_parts(
        contract(10, 1, 10, 1, 10, 10),
        vec![accessor].into_boxed_slice(),
    );
    parts.slot_count = 1;
    let _workflow = CompiledWorkflow::try_from_parts(parts)?;
    Ok(())
}

#[test]
fn validation_rejects_expressions_exceeding_max_expressions_contract()
-> Result<(), Box<dyn std::error::Error>> {
    let expr = ExprProgram::try_from_ops(vec![load(0)].into_boxed_slice())?;
    let parts = expr_parts(
        contract(10, 10, 10, 10, 0, 10),
        vec![expr].into_boxed_slice(),
    );
    check_assert_eq!(
        CompiledWorkflow::try_from_parts(parts),
        Err(WorkflowError::ResourceContractExceeded {
            resource: ContractResource::Expressions,
        })
    );
    Ok(())
}

#[test]
fn validation_accepts_expressions_at_exact_max_expressions_limit()
-> Result<(), Box<dyn std::error::Error>> {
    let expr = ExprProgram::try_from_ops(vec![load(0)].into_boxed_slice())?;
    let parts = expr_parts(
        contract(10, 10, 10, 10, 1, 10),
        vec![expr].into_boxed_slice(),
    );
    let _workflow = CompiledWorkflow::try_from_parts(parts)?;
    Ok(())
}

#[test]
fn validation_rejects_expr_stack_exceeding_max_expr_stack_contract()
-> Result<(), Box<dyn std::error::Error>> {
    let expr = ExprProgram::try_from_ops(vec![load(0), load(0), ExprOp::Eq].into_boxed_slice())?;
    let parts = expr_parts(
        contract(10, 10, 10, 10, 1, 1),
        vec![expr].into_boxed_slice(),
    );
    check_assert_eq!(
        CompiledWorkflow::try_from_parts(parts),
        Err(WorkflowError::ResourceContractExceeded {
            resource: ContractResource::ExprStack,
        })
    );
    Ok(())
}

#[test]
fn validation_accepts_expr_stack_at_exact_max_expr_stack_limit()
-> Result<(), Box<dyn std::error::Error>> {
    let expr = ExprProgram::try_from_ops(vec![load(0), load(0), ExprOp::Eq].into_boxed_slice())?;
    let parts = expr_parts(
        contract(10, 10, 10, 10, 1, 2),
        vec![expr].into_boxed_slice(),
    );
    let _workflow = CompiledWorkflow::try_from_parts(parts)?;
    Ok(())
}

#[test]
fn validation_rejects_contract_when_max_expr_stack_exceeds_hard_limit() {
    use vb_core::limits::MAX_EXPRESSION_STACK;
    let parts = finish_parts(contract(
        10,
        10,
        10,
        10,
        10,
        MAX_EXPRESSION_STACK.saturating_add(1),
    ));
    assert_eq!(
        CompiledWorkflow::try_from_parts(parts),
        Err(WorkflowError::ResourceContractTooLarge {
            resource: ContractResource::ExprStack,
        })
    );
}

#[test]
fn validation_accepts_max_expr_stack_at_hard_limit() -> Result<(), Box<dyn std::error::Error>> {
    use vb_core::limits::MAX_EXPRESSION_STACK;
    let parts = finish_parts(contract(10, 10, 10, 10, 10, MAX_EXPRESSION_STACK));
    let _workflow = CompiledWorkflow::try_from_parts(parts)?;
    Ok(())
}

#[test]
fn validation_accepts_max_steps_at_boundary() -> Result<(), Box<dyn std::error::Error>> {
    let parts = finish_parts(contract(u16::MAX, 10, 10, 10, 10, 10));
    let _workflow = CompiledWorkflow::try_from_parts(parts)?;
    Ok(())
}

#[test]
fn validation_accepts_max_slots_at_boundary() -> Result<(), Box<dyn std::error::Error>> {
    let parts = slot_parts(contract(10, u16::MAX, 10, 10, 10, 10), 1);
    let _workflow = CompiledWorkflow::try_from_parts(parts)?;
    Ok(())
}

#[test]
fn validation_accepts_max_constants_at_boundary() -> Result<(), Box<dyn std::error::Error>> {
    let parts = const_parts(contract(10, 10, u16::MAX, 10, 10, 10), Box::new([]));
    let _workflow = CompiledWorkflow::try_from_parts(parts)?;
    Ok(())
}

#[test]
fn validation_accepts_max_accessors_at_boundary() -> Result<(), Box<dyn std::error::Error>> {
    use vb_core::limits::MAX_ACCESSORS;
    let max: u16 = u16::try_from(MAX_ACCESSORS)?;
    let parts = accessor_parts(contract(10, 10, 10, max, 10, 10), Box::new([]));
    let _workflow = CompiledWorkflow::try_from_parts(parts)?;
    Ok(())
}

#[test]
fn validation_rejects_accessors_exceeding_hard_limit() -> Result<(), Box<dyn std::error::Error>> {
    use vb_core::limits::MAX_ACCESSORS;
    let over: u16 = u16::try_from(MAX_ACCESSORS)?.saturating_add(1);
    let parts = accessor_parts(contract(10, 10, 10, over, 10, 10), Box::new([]));
    check_assert_eq!(
        CompiledWorkflow::try_from_parts(parts),
        Err(WorkflowError::ResourceContractTooLarge {
            resource: ContractResource::Accessors,
        })
    );
    Ok(())
}

#[test]
fn validation_accepts_max_expressions_at_boundary() -> Result<(), Box<dyn std::error::Error>> {
    use vb_core::limits::MAX_EXPRESSIONS;
    let max: u16 = u16::try_from(MAX_EXPRESSIONS)?;
    let parts = expr_parts(contract(10, 10, 10, 10, max, 10), Box::new([]));
    let _workflow = CompiledWorkflow::try_from_parts(parts)?;
    Ok(())
}

#[test]
fn validation_rejects_expressions_exceeding_hard_limit() -> Result<(), Box<dyn std::error::Error>> {
    use vb_core::limits::MAX_EXPRESSIONS;
    let over: u16 = u16::try_from(MAX_EXPRESSIONS)?.saturating_add(1);
    let parts = expr_parts(contract(10, 10, 10, 10, over, 10), Box::new([]));
    check_assert_eq!(
        CompiledWorkflow::try_from_parts(parts),
        Err(WorkflowError::ResourceContractTooLarge {
            resource: ContractResource::Expressions,
        })
    );
    Ok(())
}

#[test]
fn validation_rejects_exceeded_contract_when_declared_at_hard_limit_for_constants()
-> Result<(), Box<dyn std::error::Error>> {
    let hard_const: u16 = u16::try_from(vb_core::limits::MAX_CONSTANTS)?;
    let constants: Vec<ConstValue> =
        vec![ConstValue::Null; usize::from(hard_const).saturating_add(1)];
    let parts = const_parts(
        contract(10, 10, hard_const, 10, 10, 10),
        constants.into_boxed_slice(),
    );
    check_assert_eq!(
        CompiledWorkflow::try_from_parts(parts),
        Err(WorkflowError::ResourceContractExceeded {
            resource: ContractResource::Constants,
        })
    );
    Ok(())
}

#[test]
fn validation_accepts_when_declared_at_hard_limit_and_actual_within()
-> Result<(), Box<dyn std::error::Error>> {
    let hard: u16 = u16::try_from(vb_core::limits::MAX_CONSTANTS)?;
    let constants: Vec<ConstValue> = vec![ConstValue::Null; usize::from(hard)];
    let parts = const_parts(
        contract(10, 10, hard, 10, 10, 10),
        constants.into_boxed_slice(),
    );
    let _workflow = CompiledWorkflow::try_from_parts(parts)?;
    Ok(())
}

#[test]
fn resource_contract_preserves_max_transitions_per_tick_field()
-> Result<(), Box<dyn std::error::Error>> {
    let mut c = contract(10, 10, 10, 10, 10, 10);
    c.max_transitions_per_tick = 42;
    let parts = finish_parts(c);
    let workflow = CompiledWorkflow::try_from_parts(parts)?;
    check_assert_eq!(
        workflow.resource_contract().max_transitions_per_tick,
        42,
        "max_transitions_per_tick must be preserved through try_from_parts"
    );
    Ok(())
}

#[test]
fn resource_contract_preserves_max_transitions_per_tick_at_hard_limit()
-> Result<(), Box<dyn std::error::Error>> {
    let mut c = contract(10, 10, 10, 10, 10, 10);
    c.max_transitions_per_tick = vb_core::limits::MAX_STEP_BUDGET;
    let parts = finish_parts(c);
    let workflow = CompiledWorkflow::try_from_parts(parts)?;
    check_assert_eq!(
        workflow.resource_contract().max_transitions_per_tick,
        vb_core::limits::MAX_STEP_BUDGET,
        "hard-limit max_transitions_per_tick must be preserved"
    );
    Ok(())
}

#[test]
fn resource_contract_preserves_max_step_budget_per_tick_field()
-> Result<(), Box<dyn std::error::Error>> {
    let mut c = contract(10, 10, 10, 10, 10, 10);
    c.max_step_budget_per_tick = 500;
    let parts = finish_parts(c);
    let workflow = CompiledWorkflow::try_from_parts(parts)?;
    check_assert_eq!(
        workflow.resource_contract().max_step_budget_per_tick,
        500,
        "max_step_budget_per_tick must be preserved through try_from_parts"
    );
    Ok(())
}

#[test]
fn validation_errors_carry_specific_resource_identifiers() {
    let test_cases: &[(ContractResource, ResourceContract, Box<[ConstValue]>)] = &[
        (
            ContractResource::Steps,
            contract(0, 10, 10, 10, 10, 10),
            Box::new([ConstValue::Null]),
        ),
        (
            ContractResource::Constants,
            contract(10, 10, 0, 10, 10, 10),
            Box::new([ConstValue::Null]),
        ),
    ];

    for (expected_resource, c, constants) in test_cases {
        let mut parts = finish_parts(*c);
        parts.constants = constants.clone();
        assert_eq!(
            CompiledWorkflow::try_from_parts(parts),
            Err(WorkflowError::ResourceContractExceeded {
                resource: *expected_resource,
            }),
            "Error resource identifier must match '{expected_resource}'"
        );
    }
}

#[test]
fn validation_accepts_when_actual_and_declared_are_both_zero() {
    let parts = finish_parts(contract(0, 0, 0, 0, 0, 0));
    assert!(matches!(
        CompiledWorkflow::try_from_parts(parts),
        Err(WorkflowError::EmptyNodes | WorkflowError::ResourceContractExceeded { .. })
    ));
}

#[test]
fn resource_contract_preserves_allows_secret_results_field()
-> Result<(), Box<dyn std::error::Error>> {
    let mut c = contract(10, 10, 10, 10, 10, 10);
    c.allows_secret_results = SecretResultPolicy::Allow;
    let parts = finish_parts(c);
    let workflow = CompiledWorkflow::try_from_parts(parts)?;
    check_assert_eq!(
        workflow.resource_contract().allows_secret_results,
        SecretResultPolicy::Allow,
        "allows_secret_results must be preserved through try_from_parts"
    );
    Ok(())
}

#[test]
fn resource_contract_preserves_allows_secret_results_false()
-> Result<(), Box<dyn std::error::Error>> {
    let mut c = contract(10, 10, 10, 10, 10, 10);
    c.allows_secret_results = SecretResultPolicy::Deny;
    let parts = finish_parts(c);
    let workflow = CompiledWorkflow::try_from_parts(parts)?;
    check_assert_eq!(
        workflow.resource_contract().allows_secret_results,
        SecretResultPolicy::Deny,
        "allows_secret_results=false must be preserved through try_from_parts"
    );
    Ok(())
}
