use super::super::resource_limits::check_actual_within_declared as within;
use super::super::{CompiledNodeKind as K, ContractResource as R, ResourceContract, WorkflowError};

pub(super) fn validate(kind: &K, contract: &ResourceContract) -> Result<(), WorkflowError> {
    match kind {
        K::ForEachStart { limit, .. } | K::ForEachConcurrentStart { limit, .. } => {
            amount(R::CollectItems, limit.get(), contract.max_collect_items)
        }
        K::CollectStart {
            limit, page_size, ..
        } => {
            amount(R::CollectItems, limit.get(), contract.max_collect_items)?;
            amount(R::CollectItems, *page_size, contract.max_collect_items)
        }
        K::TogetherStart { branches, .. } => {
            within(R::Fanout, branches.len(), usize::from(contract.max_fanout))
        }
        K::TogetherJoin { branch_count, .. } => within(
            R::Fanout,
            usize::from(branch_count.get()),
            usize::from(contract.max_fanout),
        ),
        _ => Ok(()),
    }
}

fn amount(resource: R, actual: u32, declared: u32) -> Result<(), WorkflowError> {
    if super::super::compile_limits::fits_amount(u64::from(actual), u64::from(declared)) {
        Ok(())
    } else {
        Err(WorkflowError::ResourceContractExceeded { resource })
    }
}
