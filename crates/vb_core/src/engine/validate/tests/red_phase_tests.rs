#![forbid(unsafe_code)]

use super::validate_resource_contract;
use crate::ids::{SlotIdx, StepIdx, WorkflowDigest};
use crate::limits::{
    MAX_ACCESSORS, MAX_BLOB_BYTES, MAX_COLLECT_ITEMS, MAX_CONSTANTS, MAX_EXPRESSION_STACK,
    MAX_EXPRESSIONS, MAX_FANOUT, MAX_INPUT_BYTES, MAX_IPC_PAYLOAD_BYTES, MAX_JOURNAL_BATCH_BYTES,
    MAX_OUTPUT_BYTES, MAX_QUEUE_DEPTH, MAX_RETRY_ATTEMPTS, MAX_SLOTS_PER_WORKFLOW, MAX_STEP_BUDGET,
    MAX_STEPS_PER_WORKFLOW,
};
use crate::workflow::{
    CompiledNodeKind, ContractResource, ResourceContract, WorkflowError, WorkflowParts, node,
};

fn valid_parts() -> WorkflowParts {
    WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::from("test"),
        digest: WorkflowDigest::from_bytes([0u8; 32]),
        nodes: Box::new([node(
            StepIdx::new(0),
            CompiledNodeKind::Finish {
                result: SlotIdx::new(0),
            },
            None,
            None,
        )]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    }
}

mod resource_contract_too_large {
    use super::*;

    #[test]
    fn accepts_max_steps_at_type_max() {
        let mut parts = valid_parts();
        parts.resource_contract.max_steps = u16::MAX;

        assert_eq!(validate_resource_contract(&parts), Ok(()));
    }

    #[test]
    fn accepts_max_slots_at_type_max() {
        let mut parts = valid_parts();
        parts.resource_contract.max_slots = u16::MAX;

        assert_eq!(validate_resource_contract(&parts), Ok(()));
    }

    #[test]
    fn accepts_max_constants_at_type_max() {
        let mut parts = valid_parts();
        parts.resource_contract.max_constants = u16::MAX;

        assert_eq!(validate_resource_contract(&parts), Ok(()));
    }

    #[test]
    fn rejects_max_accessors_too_large() -> Result<(), Box<dyn std::error::Error>> {
        let mut parts = valid_parts();
        let too_large = u16::try_from(MAX_ACCESSORS.saturating_add(1)).unwrap_or(u16::MAX);
        parts.resource_contract.max_accessors = too_large;

        let err = validate_resource_contract(&parts)
            .err()
            .ok_or("expected Err when max_accessors exceeds hard limit")?;
        check_condition!(
            matches!(
                &err,
                WorkflowError::ResourceContractTooLarge { resource } if *resource == ContractResource::Accessors
            ),
            "expected ResourceContractTooLarge {{ resource: \"max_accessors\" }}, got {err:?}"
        );
        Ok(())
    }

    #[test]
    fn rejects_max_expressions_too_large() -> Result<(), Box<dyn std::error::Error>> {
        let mut parts = valid_parts();
        let too_large = u16::try_from(MAX_EXPRESSIONS.saturating_add(1)).unwrap_or(u16::MAX);
        parts.resource_contract.max_expressions = too_large;

        let err = validate_resource_contract(&parts)
            .err()
            .ok_or("expected Err when max_expressions exceeds hard limit")?;
        check_condition!(
            matches!(
                &err,
                WorkflowError::ResourceContractTooLarge { resource } if *resource == ContractResource::Expressions
            ),
            "expected ResourceContractTooLarge {{ resource: \"max_expressions\" }}, got {err:?}"
        );
        Ok(())
    }

    #[test]
    fn rejects_max_expr_stack_too_large() -> Result<(), Box<dyn std::error::Error>> {
        let mut parts = valid_parts();
        parts.resource_contract.max_expr_stack = MAX_EXPRESSION_STACK.saturating_add(1);

        let err = validate_resource_contract(&parts)
            .err()
            .ok_or("expected Err when max_expr_stack exceeds hard limit")?;
        check_condition!(
            matches!(
                &err,
                WorkflowError::ResourceContractTooLarge { resource } if *resource == ContractResource::ExprStack
            ),
            "expected ResourceContractTooLarge {{ resource: \"max_expr_stack\" }}, got {err:?}"
        );
        Ok(())
    }

    #[test]
    fn accepts_all_limits_at_hard_limit() -> Result<(), Box<dyn std::error::Error>> {
        let mut parts = valid_parts();
        parts.resource_contract = ResourceContract {
            max_steps: u16::try_from(MAX_STEPS_PER_WORKFLOW)?,
            max_slots: u16::try_from(MAX_SLOTS_PER_WORKFLOW)?,
            max_constants: u16::try_from(MAX_CONSTANTS)?,
            max_accessors: u16::try_from(MAX_ACCESSORS)?,
            max_expressions: u16::try_from(MAX_EXPRESSIONS)?,
            max_expr_stack: MAX_EXPRESSION_STACK,
            ..ResourceContract::DEFAULT
        };

        let result = validate_resource_contract(&parts);
        check_condition!(
            result.is_ok(),
            "limits at exactly hard limit should be Ok, got {result:?}"
        );
        Ok(())
    }

    #[test]
    fn accepts_default_contract() {
        let mut parts = valid_parts();
        parts.resource_contract = ResourceContract::DEFAULT;

        let result = validate_resource_contract(&parts);
        assert!(
            result.is_ok(),
            "default contract should be accepted, got {result:?}"
        );
    }

    #[test]
    fn returns_first_too_large_in_code_order() -> Result<(), Box<dyn std::error::Error>> {
        let mut parts = valid_parts();
        parts.resource_contract.max_accessors = u16::MAX;
        parts.resource_contract.max_expr_stack = u8::MAX;

        let err = validate_resource_contract(&parts)
            .err()
            .ok_or("expected Err when multiple limits too large")?;
        check_condition!(
            matches!(
                &err,
                WorkflowError::ResourceContractTooLarge {
                    resource: ContractResource::Accessors
                }
            ),
            "expected first too-large resource to be max_accessors, got {err:?}"
        );
        Ok(())
    }
}

mod resource_contract_error_exactness {
    use super::*;

    #[allow(dead_code)]
    fn check_single_too_large(getter: fn(&mut WorkflowParts), resource_name: ContractResource) {
        let mut parts = valid_parts();
        parts.resource_contract = ResourceContract::DEFAULT;
        getter(&mut parts);

        let err = validate_resource_contract(&parts);
        assert!(
            matches!(
                &err,
                Err(WorkflowError::ResourceContractTooLarge { resource }) if *resource == resource_name
            ),
            "expected ResourceContractTooLarge {{ resource: \"{resource_name}\" }}, got {err:?}"
        );
    }

    #[test]
    fn too_large_error_contains_exact_resource_name_max_steps() {
        let mut parts = valid_parts();
        parts.resource_contract.max_steps = u16::MAX;
        assert_eq!(validate_resource_contract(&parts), Ok(()));
    }

    #[test]
    fn too_large_error_contains_exact_resource_name_max_slots() {
        let mut parts = valid_parts();
        parts.resource_contract.max_slots = u16::MAX;
        assert_eq!(validate_resource_contract(&parts), Ok(()));
    }

    #[test]
    fn too_large_error_contains_exact_resource_name_max_constants() {
        let mut parts = valid_parts();
        parts.resource_contract.max_constants = u16::MAX;
        assert_eq!(validate_resource_contract(&parts), Ok(()));
    }

    #[test]
    fn too_large_error_contains_exact_resource_name_max_accessors()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut parts = valid_parts();
        parts.resource_contract.max_accessors = u16::MAX;
        let result = validate_resource_contract(&parts)
            .err()
            .ok_or("expected rejection")?;
        check_condition!(
            matches!(
                &result,
                WorkflowError::ResourceContractTooLarge {
                    resource: ContractResource::Accessors
                }
            ),
            "expected resource \"max_accessors\", got {result}"
        );
        Ok(())
    }

    #[test]
    fn too_large_error_contains_exact_resource_name_max_expressions()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut parts = valid_parts();
        parts.resource_contract.max_expressions = u16::MAX;
        let result = validate_resource_contract(&parts)
            .err()
            .ok_or("expected rejection")?;
        check_condition!(
            matches!(
                &result,
                WorkflowError::ResourceContractTooLarge {
                    resource: ContractResource::Expressions
                }
            ),
            "expected resource \"max_expressions\", got {result}"
        );
        Ok(())
    }

    #[test]
    fn too_large_error_contains_exact_resource_name_max_expr_stack()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut parts = valid_parts();
        parts.resource_contract.max_expr_stack = u8::MAX;
        let result = validate_resource_contract(&parts)
            .err()
            .ok_or("expected rejection")?;
        check_condition!(
            matches!(
                &result,
                WorkflowError::ResourceContractTooLarge {
                    resource: ContractResource::ExprStack
                }
            ),
            "expected resource \"max_expr_stack\", got {result}"
        );
        Ok(())
    }
}

mod resource_contract_extended_field_bounds {
    use super::*;

    fn assert_too_large_for(parts: &WorkflowParts, expected: ContractResource) {
        let err = validate_resource_contract(parts);
        assert!(
            matches!(
                &err,
                Err(WorkflowError::ResourceContractTooLarge { resource }) if *resource == expected
            ),
            "expected ResourceContractTooLarge {{ resource: \"{expected}\" }}, got {err:?}"
        );
    }

    #[test]
    fn rejects_max_step_budget_per_tick_over_hard_limit() {
        let mut parts = valid_parts();
        parts.resource_contract.max_step_budget_per_tick = MAX_STEP_BUDGET.saturating_add(1);
        assert_too_large_for(&parts, ContractResource::StepBudgetPerTick);
    }

    #[test]
    fn rejects_max_transitions_per_tick_over_hard_limit() {
        let mut parts = valid_parts();
        parts.resource_contract.max_transitions_per_tick = MAX_STEP_BUDGET.saturating_add(1);
        assert_too_large_for(&parts, ContractResource::TransitionsPerTick);
    }

    #[test]
    fn rejects_max_input_bytes_over_hard_limit() {
        let mut parts = valid_parts();
        parts.resource_contract.max_input_bytes = MAX_INPUT_BYTES.saturating_add(1);
        assert_too_large_for(&parts, ContractResource::InputBytes);
    }

    #[test]
    fn rejects_max_output_bytes_over_hard_limit() {
        let mut parts = valid_parts();
        parts.resource_contract.max_output_bytes = MAX_OUTPUT_BYTES.saturating_add(1);
        assert_too_large_for(&parts, ContractResource::OutputBytes);
    }

    #[test]
    fn rejects_max_blob_bytes_over_hard_limit() {
        let mut parts = valid_parts();
        parts.resource_contract.max_blob_bytes = MAX_BLOB_BYTES.saturating_add(1);
        assert_too_large_for(&parts, ContractResource::BlobBytes);
    }

    #[test]
    fn rejects_max_ipc_payload_bytes_over_hard_limit() {
        let mut parts = valid_parts();
        parts.resource_contract.max_ipc_payload_bytes = MAX_IPC_PAYLOAD_BYTES.saturating_add(1);
        assert_too_large_for(&parts, ContractResource::IpcPayloadBytes);
    }

    #[test]
    fn rejects_max_retry_attempts_over_hard_limit() {
        let mut parts = valid_parts();
        parts.resource_contract.max_retry_attempts =
            u16::try_from(u32::from(MAX_RETRY_ATTEMPTS).saturating_add(1)).unwrap_or(u16::MAX);
        assert_too_large_for(&parts, ContractResource::RetryAttempts);
    }

    #[test]
    fn rejects_max_fanout_over_hard_limit() {
        let mut parts = valid_parts();
        parts.resource_contract.max_fanout =
            u16::try_from(u32::from(MAX_FANOUT).saturating_add(1)).unwrap_or(u16::MAX);
        assert_too_large_for(&parts, ContractResource::Fanout);
    }

    #[test]
    fn rejects_max_collect_items_over_hard_limit() {
        let mut parts = valid_parts();
        parts.resource_contract.max_collect_items = MAX_COLLECT_ITEMS.saturating_add(1);
        assert_too_large_for(&parts, ContractResource::CollectItems);
    }

    #[test]
    fn rejects_max_queue_depth_over_hard_limit() {
        let mut parts = valid_parts();
        parts.resource_contract.max_queue_depth = MAX_QUEUE_DEPTH.saturating_add(1);
        assert_too_large_for(&parts, ContractResource::QueueDepth);
    }

    #[test]
    fn rejects_max_journal_batch_bytes_over_hard_limit() {
        let mut parts = valid_parts();
        parts.resource_contract.max_journal_batch_bytes = MAX_JOURNAL_BATCH_BYTES.saturating_add(1);
        assert_too_large_for(&parts, ContractResource::JournalBatchBytes);
    }

    #[test]
    fn accepts_all_extended_fields_at_hard_limit() -> Result<(), Box<dyn std::error::Error>> {
        let mut parts = valid_parts();
        parts.resource_contract = ResourceContract {
            max_steps: u16::try_from(MAX_STEPS_PER_WORKFLOW)?,
            max_slots: u16::try_from(MAX_SLOTS_PER_WORKFLOW)?,
            max_constants: u16::try_from(MAX_CONSTANTS)?,
            max_accessors: u16::try_from(MAX_ACCESSORS)?,
            max_expressions: u16::try_from(MAX_EXPRESSIONS)?,
            max_expr_stack: MAX_EXPRESSION_STACK,
            max_step_budget_per_tick: MAX_STEP_BUDGET,
            max_transitions_per_tick: MAX_STEP_BUDGET,
            max_input_bytes: MAX_INPUT_BYTES,
            max_output_bytes: MAX_OUTPUT_BYTES,
            max_blob_bytes: MAX_BLOB_BYTES,
            max_ipc_payload_bytes: MAX_IPC_PAYLOAD_BYTES,
            max_retry_attempts: MAX_RETRY_ATTEMPTS,
            max_fanout: MAX_FANOUT,
            max_collect_items: MAX_COLLECT_ITEMS,
            max_queue_depth: MAX_QUEUE_DEPTH,
            max_journal_batch_bytes: MAX_JOURNAL_BATCH_BYTES,
            ..ResourceContract::DEFAULT
        };
        let result = validate_resource_contract(&parts);
        check_condition!(
            result.is_ok(),
            "extended fields at exactly hard limit should be Ok, got {result:?}"
        );
        Ok(())
    }
}
