use crate::workflow::{ContractResource, WorkflowError, WorkflowParts};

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
