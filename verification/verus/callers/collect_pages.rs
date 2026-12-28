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

#[path = "crates/vb_runtime/src/primitives/collect/execute.rs"]
mod execute {
pub(crate) fn collect_next_with_policy<P: super::body_entry::BodyEntryPolicy>(
    run: &mut RunFrame,
    store: &mut ValueStore,
    states: &mut CollectStates,
    collector_slot: SlotIdx,
    body: StepIdx,
    done: StepIdx,
) -> Result<vb_core::EngineSignal, EngineError> {
    let current_id = expect_list(*run.read_slot(collector_slot)?)?;
    let current = store.list(current_id)?;
    if !page_kernel::progresses(current.len()) {
        return accept_empty_collect_page(run, states, collector_slot, current_id, done);
    }
    let plan = build_collect_next_plan(run, store, states, collector_slot, current_id)?;
    finish_collect_next_plan::<P>(
        run,
        store,
        states,
        CollectNextFinishRequest {
            collector_slot,
            plan,
            body,
            done,
        },
    )
}

fn accept_empty_collect_page(
    run: &mut RunFrame,
    states: &mut CollectStates,
    collector_slot: SlotIdx,
    current_id: ListId,
    done: StepIdx,
) -> Result<vb_core::EngineSignal, EngineError> {
    if states.capture_state(run.run_id(), collector_slot).is_some() {
        let state = states.require_current_page(run.run_id(), collector_slot, current_id)?;
        if !page_kernel::within(state.item_count, state.cursor) {
            return Err(EngineError::InvalidCompiledWorkflow {
                reason: "collect empty page before terminal cursor",
            });
        }
        preflight_slot_writes(run, &[], done)?;
        states.remove(run.run_id(), collector_slot);
    }
    jump_to(run, done)
}

fn build_collect_next_plan(
    run: &RunFrame,
    store: &ValueStore,
    states: &CollectStates,
    collector_slot: SlotIdx,
    current_id: ListId,
) -> Result<CollectNextPlan, EngineError> {
    let state = states.require_current_page(run.run_id(), collector_slot, current_id)?;
    check_time_limit(&state)?;
    let source_items = store.list(state.source)?;
    validate_collect_state(&state, source_items.len())?;
    validate_cursor_in_source(&state, source_items.len())?;
    if page_kernel::within(state.item_count, state.cursor) {
        return Ok(None);
    }
    let page = copy_page_range(source_items, state.cursor, state.page_size)?;
    let page_len = page.len();
    Ok(Some((state, page, page_len)))
}

fn validate_cursor_in_source(
    state: &CollectPaginationState,
    source_len: usize,
) -> Result<(), EngineError> {
    if !page_kernel::within(state.cursor, source_len) {
        return Err(EngineError::InternalInvariantViolation {
            reason: "collect cursor beyond source items".into(),
        });
    }
    Ok(())
}

}

#[path = "crates/vb_runtime/src/primitives/collect/execute_helpers.rs"]
mod execute_helpers {
pub(super) fn finish_collect_start(
    run: &mut RunFrame,
    store: &mut ValueStore,
    states: &mut CollectStates,
    plan: CollectStartPlan,
    finish: CollectStartFinishRequest,
) -> Result<vb_core::EngineSignal, EngineError> {
    if !page_kernel::progresses(plan.page.len()) {
        return finish_empty_collect_start(
            run,
            store,
            states,
            plan.collector,
            plan.source_taint,
            finish.done,
        );
    }
    finish_nonempty_collect_start(run, store, states, plan, finish)
}

}
