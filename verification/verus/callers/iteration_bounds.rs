const CALLS: [&str; 2] = ["iteration_bounds::admits", "iteration_bounds::has_item"];

#[path = "crates/vb_runtime/src/primitives/for_each.rs"]
mod for_each {
fn prepare_for_each_advance(
    run: &RunFrame,
    store: &ValueStore,
    seed: ForEachAdvanceSeed,
    output: Option<SlotIdx>,
    body: StepIdx,
) -> Result<Option<ForEachAdvancePlan>, EngineError> {
    let source = store.list(seed.source_id)?;
    if !super::iteration_bounds::has_item(seed.cursor, source.len()) {
        return Ok(None);
    }
    let item_output = require_output(output, run.pc())?;
    let (item, item_taint) =
        next_for_each_item(store, seed.source_id, seed.cursor, seed.iter_taint)?;
    Ok(Some(ForEachAdvancePlan {
        iterator_slot: seed.iterator_slot,
        item_output,
        item,
        item_taint,
        iter_taint: seed.iter_taint,
        source_id: seed.source_id,
        cursor: seed.cursor,
        body,
    }))
}

}

#[path = "crates/vb_runtime/src/primitives/for_each/start.rs"]
mod start {
pub(super) fn for_each_start_with_request(
    run: &mut RunFrame,
    store: &mut ValueStore,
    request: ForEachStartRequest,
) -> Result<vb_core::EngineSignal, EngineError> {
    let list_id = expect_list(*run.read_slot(request.input)?)?;
    let input_taint = run.read_taint(request.input)?;
    let items = store.list(list_id)?;
    validate_for_each_limit(items.len(), request.limit)?;
    let iter_output = require_output(request.output, run.pc())?;
    if !crate::primitives::iteration_bounds::has_item(0, items.len()) {
        return start_empty_iteration(run, store, iter_output, input_taint, request.done);
    }
    let plan = first_iteration_plan(request, store, list_id, input_taint, iter_output, items)?;
    start_first_iteration(run, store, plan)
}

fn validate_for_each_limit(item_count: usize, limit: FanoutLimit) -> Result<(), EngineError> {
    if !crate::primitives::iteration_bounds::admits(item_count, limit.as_usize()) {
        return Err(EngineError::IterationLimitExceeded {
            resource: "for_each_limit",
        });
    }
    Ok(())
}

}

#[path = "crates/vb_runtime/src/primitives/reduce.rs"]
mod reduce {
fn bounded_input(
    run: &RunFrame,
    store: &ValueStore,
    input: SlotIdx,
    limit: u32,
) -> Result<(ListId, Taint), EngineError> {
    let list_id = expect_list(*run.read_slot(input)?)?;
    let input_taint = run.read_taint(input)?;
    let items = store.list(list_id)?;
    let limit = usize::try_from(limit).map_err(|_| EngineError::IterationLimitExceeded {
        resource: "reduce_limit",
    })?;
    if !super::iteration_bounds::admits(items.len(), limit) {
        return Err(EngineError::IterationLimitExceeded {
            resource: "reduce_limit",
        });
    }
    Ok((list_id, input_taint))
}

fn prepare_reduce_advance(
    run: &RunFrame,
    store: &ValueStore,
    seed: ReduceAdvanceSeed,
    output: Option<SlotIdx>,
    body: StepIdx,
) -> Result<Option<ReduceAdvancePlan>, EngineError> {
    let source = store.list(seed.source_id)?;
    if !super::iteration_bounds::has_item(seed.cursor, source.len()) {
        return Ok(None);
    }
    let item_output = require_output(output, run.pc())?;
    let (item, item_taint) =
        reduce_advance_item(store, source, seed.source_id, seed.cursor, seed.iter_taint)?;
    Ok(Some(ReduceAdvancePlan {
        iterator_slot: seed.iterator_slot,
        item_output,
        item,
        item_taint,
        iter_taint: seed.iter_taint,
        source_id: seed.source_id,
        cursor: seed.cursor,
        body,
    }))
}

}

#[path = "crates/vb_runtime/src/primitives/reduce/start.rs"]
mod start {
pub(super) fn reduce_start_with_request(
    plan: &CompiledWorkflow,
    run: &mut RunFrame,
    store: &mut ValueStore,
    request: ReduceStartRequest,
) -> Result<vb_core::EngineSignal, EngineError> {
    let (list_id, input_taint) = bounded_input(run, store, request.input, request.limit)?;
    let init_value = get_initial_value(plan, request.initial)?;
    let items = store.list(list_id)?;
    if !crate::primitives::iteration_bounds::has_item(0, items.len()) {
        return finish_empty_reduce(run, request.accumulator, init_value, request.done);
    }
    let iter_output = require_output(request.output, run.pc())?;
    let first = get_first_item(items)?;
    start_nonempty_reduce_from_preparation(
        run,
        store,
        ReduceStartPreparation {
            request,
            list_id,
            input_taint,
            init_value,
            iter_output,
            first,
        },
    )
}

}
