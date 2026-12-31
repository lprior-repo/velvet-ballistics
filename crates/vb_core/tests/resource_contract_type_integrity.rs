#![forbid(unsafe_code)]

#[macro_use]
#[path = "common/checks.rs"]
mod checks;

#[path = "common/finish_input.rs"]
mod finish_input;

use vb_core::ResourceContract;
use vb_core::workflow::{SecretResultPolicy, node};

#[test]
fn resource_contract_canonical_type_has_17_fields() {
    let c = ResourceContract {
        max_steps: 1,
        max_slots: 1,
        max_constants: 1,
        max_accessors: 1,
        max_expressions: 1,
        max_expr_stack: 1,
        max_step_budget_per_tick: 1,
        max_transitions_per_tick: 1,
        max_input_bytes: 1,
        max_output_bytes: 1,
        max_blob_bytes: 1,
        max_ipc_payload_bytes: 1,
        max_retry_attempts: 1,
        max_fanout: 1,
        max_collect_items: 1,
        max_queue_depth: 1,
        max_journal_batch_bytes: 1,
        allows_secret_results: SecretResultPolicy::Deny,
    };

    assert_eq!(c.max_steps, 1);
    assert_eq!(c.max_slots, 1);
    assert_eq!(c.max_constants, 1);
    assert_eq!(c.max_accessors, 1);
    assert_eq!(c.max_expressions, 1);
    assert_eq!(c.max_expr_stack, 1);
    assert_eq!(c.max_step_budget_per_tick, 1);
    assert_eq!(c.max_transitions_per_tick, 1);
    assert_eq!(c.max_input_bytes, 1);
    assert_eq!(c.max_output_bytes, 1);
    assert_eq!(c.max_blob_bytes, 1);
    assert_eq!(c.max_ipc_payload_bytes, 1);
    assert_eq!(c.max_retry_attempts, 1);
    assert_eq!(c.max_fanout, 1);
    assert_eq!(c.max_collect_items, 1);
    assert_eq!(c.max_queue_depth, 1);
    assert_eq!(c.max_journal_batch_bytes, 1);
    assert_eq!(c.allows_secret_results, SecretResultPolicy::Deny);
}

#[test]
fn compiled_workflow_accepts_17_field_resource_contract() -> Result<(), Box<dyn std::error::Error>>
{
    use vb_core::{
        CompiledNodeKind, CompiledWorkflow, ConstValue, StepIdx, WorkflowDigest, WorkflowParts,
    };

    let mut c = ResourceContract::DEFAULT;
    c.max_transitions_per_tick = 100;
    c.allows_secret_results = SecretResultPolicy::Allow;

    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: finish_input::slots(),
        name: Box::<str>::from("type_integrity_test"),
        digest: WorkflowDigest::from_bytes([0xCA; 32]),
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
        resource_contract: c,
        step_names: Box::default(),
    };

    let workflow = CompiledWorkflow::try_from_parts(parts)?;
    check_assert_eq!(workflow.resource_contract().max_transitions_per_tick, 100);
    check_assert_eq!(
        workflow.resource_contract().allows_secret_results,
        SecretResultPolicy::Allow
    );
    Ok(())
}

#[test]
fn compiled_workflow_resource_contract_returns_full_17_field_contract()
-> Result<(), Box<dyn std::error::Error>> {
    use vb_core::{
        CompiledNodeKind, CompiledWorkflow, ConstValue, StepIdx, WorkflowDigest, WorkflowParts,
    };

    let mut c = ResourceContract::DEFAULT;
    c.max_steps = 42;
    c.max_slots = 7;
    c.max_step_budget_per_tick = 999;
    c.max_transitions_per_tick = 888;
    c.allows_secret_results = SecretResultPolicy::Allow;

    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: finish_input::slots(),
        name: Box::<str>::from("roundtrip_test"),
        digest: WorkflowDigest::from_bytes([0x1D; 32]),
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
        resource_contract: c,
        step_names: Box::default(),
    };

    let workflow = CompiledWorkflow::try_from_parts(parts)?;
    let returned = workflow.resource_contract();

    check_assert_eq!(returned.max_steps, 42, "max_steps roundtrip");
    check_assert_eq!(returned.max_slots, 7, "max_slots roundtrip");
    check_assert_eq!(
        returned.max_step_budget_per_tick,
        999,
        "max_step_budget_per_tick roundtrip"
    );
    check_assert_eq!(
        returned.max_transitions_per_tick,
        888,
        "max_transitions_per_tick roundtrip"
    );
    check_assert_eq!(
        returned.allows_secret_results,
        SecretResultPolicy::Allow,
        "allows_secret_results roundtrip"
    );
    check_assert_eq!(
        returned.max_input_bytes,
        c.max_input_bytes,
        "max_input_bytes roundtrip"
    );
    check_assert_eq!(
        returned.max_output_bytes,
        c.max_output_bytes,
        "max_output_bytes roundtrip"
    );
    check_assert_eq!(
        returned.max_retry_attempts,
        c.max_retry_attempts,
        "max_retry_attempts roundtrip"
    );
    check_assert_eq!(returned.max_fanout, c.max_fanout, "max_fanout roundtrip");
    Ok(())
}

#[test]
fn resource_contract_default_has_reasonable_values() {
    let c = ResourceContract::DEFAULT;
    assert!(c.max_steps > 0, "DEFAULT max_steps must be > 0");
    assert!(c.max_slots > 0, "DEFAULT max_slots must be > 0");
    assert!(
        c.max_step_budget_per_tick > 0,
        "DEFAULT max_step_budget_per_tick must be > 0"
    );
    assert!(
        c.max_transitions_per_tick > 0,
        "DEFAULT max_transitions_per_tick must be > 0"
    );
    assert_eq!(
        c.allows_secret_results,
        SecretResultPolicy::Deny,
        "DEFAULT must be conservative: allows_secret_results=false"
    );
}

#[test]
fn resource_contract_is_copy() {
    let c = ResourceContract::DEFAULT;
    let c2 = c;
    assert_eq!(c, c2);
}

#[test]
fn resource_contract_all_17_fields_accessible() {
    let c = ResourceContract::DEFAULT;
    let _fields = (
        c.max_steps,
        c.max_slots,
        c.max_constants,
        c.max_accessors,
        c.max_expressions,
        c.max_expr_stack,
        c.max_step_budget_per_tick,
        c.max_transitions_per_tick,
        c.max_input_bytes,
        c.max_output_bytes,
        c.max_blob_bytes,
        c.max_ipc_payload_bytes,
        c.max_retry_attempts,
        c.max_fanout,
        c.max_collect_items,
        c.max_queue_depth,
        c.max_journal_batch_bytes,
        c.allows_secret_results,
    );
}
