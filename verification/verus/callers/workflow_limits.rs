const CALLS: [&str; 3] = ["compile_limits::fits_count", "compile_limits::fits_amount", "compile_limits::positive"];

#[path = "crates/vb_core/src/workflow/resource_limits.rs"]
mod resource_limits {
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
}

#[path = "crates/vb_core/src/workflow/validate/local_resources.rs"]
mod local_resources {
fn amount(resource: R, actual: u32, declared: u32) -> Result<(), WorkflowError> {
    if super::super::compile_limits::fits_amount(u64::from(actual), u64::from(declared)) {
        Ok(())
    } else {
        Err(WorkflowError::ResourceContractExceeded { resource })
    }
}
}

#[path = "crates/vb_core/src/workflow/validate_node_kind.rs"]
mod validate_node_kind {
fn validate_build_list(items: &[SlotIdx], slot_count: u16) -> Result<(), WorkflowError> {
    if !super::compile_limits::fits_count(items.len(), MAX_LIST_ITEMS_PER_VALUE) {
        return Err(WorkflowError::ResourceContractExceeded {
            resource: ContractResource::ListItems,
        });
    }
    validate_slots(items, slot_count)
}
fn validate_build_object(
    fields: &[(crate::ids::SymbolId, SlotIdx)],
    parts: &WorkflowParts,
) -> Result<(), WorkflowError> {
    if !super::compile_limits::fits_count(fields.len(), MAX_OBJECT_FIELDS_PER_VALUE) {
        return Err(WorkflowError::ResourceContractExceeded {
            resource: ContractResource::ObjectFields,
        });
    }
    for (_, slot) in fields {
        validate_slot(*slot, parts.slot_count)?;
    }
    Ok(())
}
}

#[path = "crates/vb_core/src/workflow/source_metadata/resources.rs"]
mod resources {
pub(crate) fn validate(parts: &WorkflowParts) -> Result<(), WorkflowError> {
    let count = parts
        .source_metadata
        .as_ref()
        .map_or(0, |metadata| metadata.symbols_count());
    if !super::super::compile_limits::fits_amount(
        u64::from(count),
        u64::from(parts.resource_contract.max_slots),
    ) {
        return Err(WorkflowError::ResourceContractExceeded {
            resource: ContractResource::Slots,
        });
    }
    Ok(())
}
}

#[path = "crates/vb_core/src/workflow/expr_program.rs"]
mod expr_program {
fn validate_expr_op_count(ops: &[ExprOp]) -> CoreResult<()> {
    if !super::compile_limits::fits_count(ops.len(), MAX_EXPRESSION_OPS) {
        Err(CoreError::ResourceLimitExceeded {
            resource: "expression ops",
        })
    } else {
        Ok(())
    }
}
fn validate_expr_stack_capacity(required: u8, capacity: u8) -> CoreResult<()> {
    if super::compile_limits::fits_amount(u64::from(required), u64::from(capacity))
        && super::compile_limits::fits_amount(u64::from(required), u64::from(MAX_EXPRESSION_STACK))
    {
        Ok(())
    } else {
        Err(CoreError::ExpressionStackOverflow { max: capacity })
    }
}
}

#[path = "crates/vb_core/src/workflow/slot_flow/budget.rs"]
mod budget {
impl Budget {
    pub(super) fn scratch(&self, additional: usize) -> FlowResult<()> {
        let cells = self
            .states
            .checked_add(additional)
            .and_then(|n| n.checked_mul(self.slots))
            .ok_or_else(capacity)?;
        if !crate::workflow::compile_limits::fits_count(cells, MAX_FACT_CELLS) {
            return Err(capacity());
        }
        Ok(())
    }
}
}

#[path = "crates/vb_core/src/workflow/concurrent/group_frame_bound.rs"]
mod group_frame_bound {
fn check_fanout(owner: StepIdx, count: u64, max: u16) -> Result<(), FrameBoundError> {
    if !super::compile_limits::fits_amount(count, u64::from(max)) {
        return Err(FrameBoundError::OverFanout {
            owner,
            actual: count,
            max,
        });
    }
    Ok(())
}
}
