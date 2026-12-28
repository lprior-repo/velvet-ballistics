const CALLS: [&str; 2] = ["page_kernel::page_end", "page_kernel::within"];

#[path = "crates/vb_runtime/src/primitives/collect/helpers.rs"]
mod helpers {
fn validate_item_limit(count: usize, limit: u32) -> Result<(), EngineError> {
    let max = usize::try_from(limit).map_err(|_| EngineError::CollectItemLimitExceeded)?;
    page_kernel::within(count, max)
        .then_some(())
        .ok_or(EngineError::CollectItemLimitExceeded)
}

fn validate_page_bound(page_size: usize, limit: u32) -> Result<(), EngineError> {
    let max = usize::try_from(limit).map_err(|_| EngineError::CollectPageLimitExceeded)?;
    page_kernel::within(page_size, max)
        .then_some(())
        .ok_or(EngineError::CollectPageLimitExceeded)
}

pub(super) fn copy_page_range(
    items: &[SlotValue],
    start: usize,
    page_size: usize,
) -> Result<Box<[SlotValue]>, EngineError> {
    let source = page_kernel::page_end(start, page_size, items.len())
        .and_then(|end| items.get(start..end))
        .ok_or_else(|| EngineError::InternalInvariantViolation {
            reason: "collect cursor beyond item count".into(),
        })?;
    let mut page = Vec::new();
    page.try_reserve_exact(source.len())
        .map_err(|_| EngineError::AllocationFailed)?;
    page.extend_from_slice(source);
    Ok(page.into_boxed_slice())
}

fn validate_collect_state(
    state: &CollectPaginationState,
    source_len: usize,
) -> Result<(), EngineError> {
    if state.page_size == 0 {
        return Err(EngineError::InvalidCompiledWorkflow {
            reason: "collect page_size must be nonzero",
        });
    }
    if !page_kernel::within(state.page_size, state.limit) {
        return Err(EngineError::CollectPageLimitExceeded);
    }
    if !page_kernel::within(state.item_count, state.limit) {
        return Err(EngineError::CollectItemLimitExceeded);
    }
    if source_len != state.item_count {
        return Err(EngineError::InvalidCompiledWorkflow {
            reason: "collect source length changed",
        });
    }
    Ok(())
}

}
