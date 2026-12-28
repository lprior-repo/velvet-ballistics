#![forbid(unsafe_code)]

use super::{ContractResource, ExprProgram, ResourceContract, WorkflowError, WorkflowParts};

pub(super) fn validate_reduce_limit(limit: u32) -> Result<(), WorkflowError> {
    let limit = usize::try_from(limit).map_err(|_| WorkflowError::ResourceContractExceeded {
        resource: ContractResource::ListItems,
    })?;
    if !super::compile_limits::fits_count(limit, crate::limits::MAX_LIST_ITEMS_PER_VALUE) {
        return Err(WorkflowError::ResourceContractExceeded {
            resource: ContractResource::ListItems,
        });
    }
    Ok(())
}
use crate::limits::{
    MAX_ACCESSORS, MAX_BLOB_BYTES, MAX_COLLECT_ITEMS, MAX_CONSTANTS, MAX_EXPRESSION_STACK,
    MAX_EXPRESSIONS, MAX_FANOUT, MAX_INPUT_BYTES, MAX_IPC_PAYLOAD_BYTES, MAX_JOURNAL_BATCH_BYTES,
    MAX_OUTPUT_BYTES, MAX_QUEUE_DEPTH, MAX_RETRY_ATTEMPTS, MAX_SLOTS_PER_WORKFLOW, MAX_STEP_BUDGET,
    MAX_STEPS_PER_WORKFLOW,
};

pub(crate) fn check_resource_contract_limits(
    contract: &ResourceContract,
) -> Result<(), WorkflowError> {
    if !super::compile_limits::fits_count(usize::from(contract.max_steps), MAX_STEPS_PER_WORKFLOW) {
        return Err(WorkflowError::ResourceContractTooLarge {
            resource: ContractResource::Steps,
        });
    }
    if !super::compile_limits::fits_count(usize::from(contract.max_slots), MAX_SLOTS_PER_WORKFLOW) {
        return Err(WorkflowError::ResourceContractTooLarge {
            resource: ContractResource::Slots,
        });
    }
    if !super::compile_limits::fits_count(usize::from(contract.max_constants), MAX_CONSTANTS) {
        return Err(WorkflowError::ResourceContractTooLarge {
            resource: ContractResource::Constants,
        });
    }
    if !super::compile_limits::fits_count(usize::from(contract.max_accessors), MAX_ACCESSORS) {
        return Err(WorkflowError::ResourceContractTooLarge {
            resource: ContractResource::Accessors,
        });
    }
    if !super::compile_limits::fits_count(usize::from(contract.max_expressions), MAX_EXPRESSIONS) {
        return Err(WorkflowError::ResourceContractTooLarge {
            resource: ContractResource::Expressions,
        });
    }
    if !super::compile_limits::fits_amount(
        u64::from(contract.max_expr_stack),
        u64::from(MAX_EXPRESSION_STACK),
    ) {
        return Err(WorkflowError::ResourceContractTooLarge {
            resource: ContractResource::ExprStack,
        });
    }
    if !super::compile_limits::fits_amount(contract.max_step_budget_per_tick, MAX_STEP_BUDGET) {
        return Err(WorkflowError::ResourceContractTooLarge {
            resource: ContractResource::StepBudgetPerTick,
        });
    }
    if !super::compile_limits::fits_amount(contract.max_transitions_per_tick, MAX_STEP_BUDGET) {
        return Err(WorkflowError::ResourceContractTooLarge {
            resource: ContractResource::TransitionsPerTick,
        });
    }
    if !super::compile_limits::fits_amount(
        u64::from(contract.max_input_bytes),
        u64::from(MAX_INPUT_BYTES),
    ) {
        return Err(WorkflowError::ResourceContractTooLarge {
            resource: ContractResource::InputBytes,
        });
    }
    if !super::compile_limits::fits_amount(
        u64::from(contract.max_output_bytes),
        u64::from(MAX_OUTPUT_BYTES),
    ) {
        return Err(WorkflowError::ResourceContractTooLarge {
            resource: ContractResource::OutputBytes,
        });
    }
    if !super::compile_limits::fits_amount(contract.max_blob_bytes, MAX_BLOB_BYTES) {
        return Err(WorkflowError::ResourceContractTooLarge {
            resource: ContractResource::BlobBytes,
        });
    }
    if !super::compile_limits::fits_amount(
        u64::from(contract.max_ipc_payload_bytes),
        u64::from(MAX_IPC_PAYLOAD_BYTES),
    ) {
        return Err(WorkflowError::ResourceContractTooLarge {
            resource: ContractResource::IpcPayloadBytes,
        });
    }
    if !super::compile_limits::fits_amount(
        u64::from(contract.max_retry_attempts),
        u64::from(MAX_RETRY_ATTEMPTS),
    ) {
        return Err(WorkflowError::ResourceContractTooLarge {
            resource: ContractResource::RetryAttempts,
        });
    }
    if !super::compile_limits::fits_amount(u64::from(contract.max_fanout), u64::from(MAX_FANOUT)) {
        return Err(WorkflowError::ResourceContractTooLarge {
            resource: ContractResource::Fanout,
        });
    }
    if !super::compile_limits::fits_amount(
        u64::from(contract.max_collect_items),
        u64::from(MAX_COLLECT_ITEMS),
    ) {
        return Err(WorkflowError::ResourceContractTooLarge {
            resource: ContractResource::CollectItems,
        });
    }
    if !super::compile_limits::fits_amount(
        u64::from(contract.max_queue_depth),
        u64::from(MAX_QUEUE_DEPTH),
    ) {
        return Err(WorkflowError::ResourceContractTooLarge {
            resource: ContractResource::QueueDepth,
        });
    }
    if !super::compile_limits::fits_amount(
        u64::from(contract.max_journal_batch_bytes),
        u64::from(MAX_JOURNAL_BATCH_BYTES),
    ) {
        return Err(WorkflowError::ResourceContractTooLarge {
            resource: ContractResource::JournalBatchBytes,
        });
    }
    Ok(())
}

pub(super) fn validate_resource_contract(parts: &WorkflowParts) -> Result<(), WorkflowError> {
    let contract = parts.resource_contract;
    check_resource_contract_limits(&contract)?;
    validate_resource_usage(parts, contract)?;
    validate_expr_stack_usage(parts.expressions.as_ref(), contract.max_expr_stack)?;
    if !super::compile_limits::positive(contract.max_step_budget_per_tick) {
        return Err(WorkflowError::ResourceContractExceeded {
            resource: ContractResource::StepBudgetPerTick,
        });
    }
    validate_transitions_nonzero(contract.max_transitions_per_tick)
}

fn validate_transitions_nonzero(max_transitions_per_tick: u64) -> Result<(), WorkflowError> {
    if !super::compile_limits::positive(max_transitions_per_tick) {
        return Err(WorkflowError::ResourceContractExceeded {
            resource: ContractResource::TransitionsPerTick,
        });
    }
    Ok(())
}

fn validate_resource_usage(
    parts: &WorkflowParts,
    contract: ResourceContract,
) -> Result<(), WorkflowError> {
    check_actual_within_declared(
        ContractResource::Steps,
        parts.nodes.len(),
        usize::from(contract.max_steps),
    )?;
    check_actual_within_declared(
        ContractResource::Slots,
        usize::from(parts.slot_count),
        usize::from(contract.max_slots),
    )?;
    check_actual_within_declared(
        ContractResource::Constants,
        parts.constants.len(),
        usize::from(contract.max_constants),
    )?;
    check_actual_within_declared(
        ContractResource::Accessors,
        parts.accessors.len(),
        usize::from(contract.max_accessors),
    )?;
    check_actual_within_declared(
        ContractResource::Expressions,
        parts.expressions.len(),
        usize::from(contract.max_expressions),
    )
}

pub(super) fn check_actual_within_declared(
    resource: ContractResource,
    actual: usize,
    declared: usize,
) -> Result<(), WorkflowError> {
    if !super::compile_limits::fits_count(actual, declared) {
        Err(WorkflowError::ResourceContractExceeded { resource })
    } else {
        Ok(())
    }
}

fn validate_expr_stack_usage(
    expressions: &[ExprProgram],
    max_expr_stack: u8,
) -> Result<(), WorkflowError> {
    if expressions.iter().any(|expression| {
        !super::compile_limits::fits_amount(
            u64::from(expression.max_stack),
            u64::from(max_expr_stack),
        )
    }) {
        Err(WorkflowError::ResourceContractExceeded {
            resource: ContractResource::ExprStack,
        })
    } else {
        Ok(())
    }
}
