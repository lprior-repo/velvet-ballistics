fn check_time_limit(state: &CollectPaginationState) -> Result<(), EngineError> {
    if let Some(limit_ms) = state.time_limit_ms {
        let elapsed = millis_since_epoch()?.saturating_sub(state.start_millis);
        if !page_kernel::timely(elapsed, limit_ms) {
            return Err(EngineError::CollectTimeLimitExceeded);
        }
    }
    Ok(())
}

use std::cell::Cell;

std::thread_local! {
    static TIME_OVERRIDE_MILLIS: Cell<Option<u64>> = const { Cell::new(None) };
}

fn millis_since_epoch() -> Result<u64, EngineError> {
    if let Some(override_val) = TIME_OVERRIDE_MILLIS.with(Cell::get) {
        return Ok(override_val);
    }
    RealTimeSource.now_millis().map_err(|err| match err {
        TimeError::BeforeEpoch => EngineError::InternalInvariantViolation {
            reason: "system time is before UNIX epoch".into(),
        },
        TimeError::Overflow => EngineError::InternalInvariantViolation {
            reason: "millis_since_epoch overflow".into(),
        },
    })
}

#[cfg(any(test, kani, feature = "test-util"))]
pub fn install_deterministic_time_source_for_test(source: DeterministicTimeSource) {
    let millis = source.now_millis().unwrap_or(0);
    TIME_OVERRIDE_MILLIS.with(|slot| slot.set(Some(millis)));
}

#[cfg(any(test, kani, feature = "test-util"))]
pub fn restore_real_time_source_for_test() {
    TIME_OVERRIDE_MILLIS.with(|slot| slot.set(None));
}

fn write_empty_collector(
    run: &mut RunFrame,
    store: &mut ValueStore,
    collector: SlotIdx,
    taint: Taint,
) -> Result<(), EngineError> {
    let empty_id = store.insert_list(Vec::<SlotValue>::new().into_boxed_slice())?;
    run.write_slot_with_taint(collector, SlotValue::List(empty_id), taint)?;
    Ok(())
}

fn validate_item_limit(count: usize, limit: u32) -> Result<(), EngineError> {
    let max = usize::try_from(limit).map_err(|_| EngineError::CollectItemLimitExceeded)?;
    page_kernel::within(count, max)
        .then_some(())
        .ok_or(EngineError::CollectItemLimitExceeded)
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

fn validate_page_bound(page_size: usize, limit: u32) -> Result<(), EngineError> {
    let max = usize::try_from(limit).map_err(|_| EngineError::CollectPageLimitExceeded)?;
    page_kernel::within(page_size, max)
        .then_some(())
        .ok_or(EngineError::CollectPageLimitExceeded)
}

fn write_collected_page_with_taint(
    run: &mut RunFrame,
    store: &mut ValueStore,
    collector: SlotIdx,
    items: Box<[SlotValue]>,
    taint: Taint,
    source: ListId,
    start: usize,
) -> Result<ListId, EngineError> {
    let mut taints = Vec::new();
    taints
        .try_reserve_exact(items.len())
        .map_err(|_| EngineError::AllocationFailed)?;
    taints.extend(
        store
            .list_items_with_taint(source)?
            .skip(start)
            .take(items.len())
            .map(|(_, item)| item),
    );
    let page_id = store.insert_list_with_taint(items, taints.into_boxed_slice())?;
    run.write_slot_with_taint(collector, SlotValue::List(page_id), taint)?;
    Ok(page_id)
}

fn copy_prefix(items: &[SlotValue], page_size: usize) -> Result<Box<[SlotValue]>, EngineError> {
    copy_page_range(items, 0, page_size)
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

fn checked_add_usize(
    left: usize,
    right: usize,
    reason: &'static str,
) -> Result<usize, EngineError> {
    left.checked_add(right).ok_or(EngineError::InternalInvariantViolation {
        reason: reason.into(),
    })
}
