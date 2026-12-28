#![forbid(unsafe_code)]

use vb_core::errors::EngineError;
use vb_core::frame::RunFrame;
use vb_core::ids::{ConstIdx, ListId, SlotIdx, StepIdx};
use vb_core::value::{SlotValue, Taint};
use vb_core::value_store::ValueStore;
use vb_core::workflow::CompiledWorkflow;

use super::helpers::{
    build_iterator_state, decode_iterator_state, expect_list, jump_to, jump_to_next,
    preflight_slot_writes, require_next_step, require_output,
};
mod start;

fn get_initial_value(plan: &CompiledWorkflow, initial: ConstIdx) -> Result<SlotValue, EngineError> {
    plan.constant(initial)
        .copied()
        .ok_or(EngineError::ConstOutOfBounds { index: initial })?
        .to_slot_value()
}

fn get_first_item(items: &[SlotValue]) -> Result<SlotValue, EngineError> {
    items
        .first()
        .copied()
        .ok_or(EngineError::InternalInvariantViolation {
            reason: "reduce items checked nonempty".into(),
        })
}

fn allocate_iterator_state(
    store: &mut ValueStore,
    list_id: ListId,
    cursor: usize,
) -> Result<ListId, EngineError> {
    let state = build_iterator_state(list_id, cursor)?;
    store.insert_list(state)
}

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
    if items.len() > limit {
        return Err(EngineError::IterationLimitExceeded {
            resource: "reduce_limit",
        });
    }
    Ok((list_id, input_taint))
}

#[allow(clippy::too_many_arguments)]
pub fn reduce_start(
    plan: &CompiledWorkflow,
    run: &mut RunFrame,
    store: &mut ValueStore,
    input: SlotIdx,
    accumulator: SlotIdx,
    initial: ConstIdx,
    limit: u32,
    body: StepIdx,
    done: StepIdx,
    output: Option<SlotIdx>,
) -> Result<vb_core::EngineSignal, EngineError> {
    start::reduce_start_with_request(
        plan,
        run,
        store,
        start::make_reduce_start_request(input, accumulator, initial, limit, body, done, output),
    )
}

pub(crate) fn reduce_next_with_policy<P: super::body_entry::BodyEntryPolicy>(
    run: &mut RunFrame,
    store: &mut ValueStore,
    iterator_slot: SlotIdx,
    _accumulator: SlotIdx,
    body: StepIdx,
    done: StepIdx,
    output: Option<SlotIdx>,
) -> Result<vb_core::EngineSignal, EngineError> {
    let state_id = expect_list(*run.read_slot(iterator_slot)?)?;
    let taint = run.read_taint(iterator_slot)?;
    let state_items = store.list(state_id)?;
    let (source, index) = decode_iterator_state(state_items)?;
    super::iteration::advance::<P>(
        run,
        store,
        super::iteration::Cursor {
            slot: iterator_slot,
            taint,
            source,
            index,
            overflow: "reduce cursor overflow",
        },
        super::iteration::Targets { output, body, done },
    )
}

pub fn reduce_next(
    run: &mut RunFrame,
    store: &mut ValueStore,
    iterator_slot: SlotIdx,
    actual_accumulator: SlotIdx,
    body: StepIdx,
    done: StepIdx,
    output: Option<SlotIdx>,
) -> Result<vb_core::EngineSignal, EngineError> {
    reduce_next_with_policy::<super::body_entry::LegacyEntry>(
        run,
        store,
        iterator_slot,
        actual_accumulator,
        body,
        done,
        output,
    )
}

pub fn reduce_finish(
    run: &mut RunFrame,
    accumulator: SlotIdx,
    output: Option<SlotIdx>,
    next: Option<StepIdx>,
    step: StepIdx,
) -> Result<vb_core::EngineSignal, EngineError> {
    let value = *run.read_slot(accumulator)?;
    let taint = run.read_taint(accumulator)?;
    let out = require_output(output, step)?;
    let target = require_next_step(run, next, step)?;
    preflight_slot_writes(run, &[out], target)?;
    run.write_slot_with_taint(out, value, taint)?;
    jump_to_next(run, Some(target), step)
}

#[cfg(test)]
#[path = "reduce/tests.rs"]
mod tests;
