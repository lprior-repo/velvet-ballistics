const CALLS: [&str; 5] = ["page_kernel::page_end", "page_kernel::within", "page_kernel::progresses", "page_kernel::stable", "page_kernel::timely"];

#[path = "crates/vb_runtime/src/primitives/collect/helpers.rs"]
mod helpers {
fn check_time_limit(state: &CollectPaginationState) -> Result<(), EngineError> {
    if let Some(limit_ms) = state.time_limit_ms {
        let elapsed = millis_since_epoch()?.saturating_sub(state.start_millis);
        if !page_kernel::timely(elapsed, limit_ms) {
            return Err(EngineError::CollectTimeLimitExceeded);
        }
    }
    Ok(())
}

fn page_size_from(raw: u32) -> Result<usize, EngineError> {
    let size = usize::try_from(raw).map_err(|_| EngineError::CollectPageLimitExceeded)?;
    if !page_kernel::progresses(size) {
        return Err(EngineError::InvalidCompiledWorkflow {
            reason: "collect page_size must be nonzero",
        });
    }
    Ok(size)
}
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

fn copy_page_range(
    items: &[SlotValue],
    start: usize,
    page_size: usize,
) -> Result<Box<[SlotValue]>, EngineError> {
    let source = page_kernel::page_end(start, page_size, items.len())
        .and_then(|end| items.get(start..end))
        .ok_or(EngineError::InternalInvariantViolation {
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
    if !page_kernel::progresses(state.page_size) {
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
    if !page_kernel::stable(source_len, state.item_count) {
        return Err(EngineError::InvalidCompiledWorkflow {
            reason: "collect source length changed",
        });
    }
    Ok(())
}

}
