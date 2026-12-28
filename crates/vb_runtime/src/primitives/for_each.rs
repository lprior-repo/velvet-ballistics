#![forbid(unsafe_code)]

use vb_core::errors::EngineError;
use vb_core::frame::RunFrame;
use vb_core::ids::{FanoutLimit, SlotIdx, StepIdx};
use vb_core::value::SlotValue;
use vb_core::value_store::ValueStore;
use vb_core::{ListId, Taint};

use super::helpers::{
    build_iterator_state, decode_iterator_state, empty_list, expect_list, jump_to, jump_to_next,
    preflight_slot_writes, require_next_step, require_output,
};
mod start;

#[allow(clippy::too_many_arguments)]
pub fn for_each_start(
    run: &mut RunFrame,
    store: &mut ValueStore,
    input: SlotIdx,
    item_slot: SlotIdx,
    limit: impl Into<FanoutLimit>,
    body: StepIdx,
    done: StepIdx,
    output: Option<SlotIdx>,
) -> Result<vb_core::EngineSignal, EngineError> {
    start::for_each_start_with_request(
        run,
        store,
        ForEachStartRequest {
            input,
            item_slot,
            limit: limit.into(),
            body,
            done,
            output,
        },
    )
}

pub(super) struct ForEachStartRequest {
    input: SlotIdx,
    item_slot: SlotIdx,
    limit: FanoutLimit,
    body: StepIdx,
    done: StepIdx,
    output: Option<SlotIdx>,
}

fn start_empty_iteration(
    run: &mut RunFrame,
    store: &mut ValueStore,
    iter_output: SlotIdx,
    input_taint: Taint,
    done: StepIdx,
) -> Result<vb_core::EngineSignal, EngineError> {
    preflight_slot_writes(run, &[iter_output], done)?;
    run.write_slot_with_taint(
        iter_output,
        SlotValue::List(store.insert_list(empty_list())?),
        input_taint,
    )?;
    jump_to(run, done)
}

struct ForEachStartPlan {
    list_id: ListId,
    first: SlotValue,
    item_taint: Taint,
    input_taint: Taint,
    item_slot: SlotIdx,
    iter_output: SlotIdx,
    body: StepIdx,
}

fn start_first_iteration(
    run: &mut RunFrame,
    store: &mut ValueStore,
    plan: ForEachStartPlan,
) -> Result<vb_core::EngineSignal, EngineError> {
    preflight_slot_writes(run, &[plan.item_slot, plan.iter_output], plan.body)?;
    let state = build_iterator_state(plan.list_id, 1)?;
    let state_id = store.insert_list(state)?;
    run.write_slot_with_taint(plan.item_slot, plan.first, plan.item_taint)?;
    run.write_slot_with_taint(
        plan.iter_output,
        SlotValue::List(state_id),
        plan.input_taint,
    )?;
    jump_to(run, plan.body)
}

pub(crate) fn for_each_next_with_policy<P: super::body_entry::BodyEntryPolicy>(
    run: &mut RunFrame,
    store: &mut ValueStore,
    iterator_slot: SlotIdx,
    body: StepIdx,
    done: StepIdx,
    output: Option<SlotIdx>,
) -> Result<vb_core::EngineSignal, EngineError> {
    let state_id = expect_list(*run.read_slot(iterator_slot)?)?;
    let taint = run.read_taint(iterator_slot)?;
    let state_items = store.list(state_id)?;
    if state_items.is_empty() {
        return jump_to(run, done);
    }
    let (source, index) = decode_iterator_state(state_items)?;
    super::iteration::advance::<P>(
        run,
        store,
        super::iteration::Cursor {
            slot: iterator_slot,
            taint,
            source,
            index,
            overflow: "for_each cursor overflow",
        },
        super::iteration::Targets { output, body, done },
    )
}

pub fn for_each_next(
    run: &mut RunFrame,
    store: &mut ValueStore,
    iterator_slot: SlotIdx,
    body: StepIdx,
    done: StepIdx,
    output: Option<SlotIdx>,
) -> Result<vb_core::EngineSignal, EngineError> {
    for_each_next_with_policy::<super::body_entry::LegacyEntry>(
        run,
        store,
        iterator_slot,
        body,
        done,
        output,
    )
}

pub fn for_each_join(
    run: &mut RunFrame,
    materialized: SlotIdx,
    output: Option<SlotIdx>,
    next: Option<StepIdx>,
    step: StepIdx,
) -> Result<vb_core::EngineSignal, EngineError> {
    let output_slot = require_output(output, step)?;
    let value = *run.read_slot(materialized)?;
    let taint = run.read_taint(materialized)?;
    expect_list(value)?;
    let target = require_next_step(run, next, step)?;
    preflight_slot_writes(run, &[output_slot], target)?;
    run.write_slot_with_taint(output_slot, value, taint)?;
    jump_to_next(run, Some(target), step)
}

#[cfg(test)]
#[path = "../for_each_tests.rs"]
mod tests;

#[cfg(test)]
mod audit_tests {
    use super::*;

    #[test]
    fn for_each_join_missing_next_does_not_mutate_output() -> proptest::test_runner::TestCaseResult
    {
        let mut run = crate::test_harness::fresh_frame(4, 8)?;
        let mut store = ValueStore::new();
        let materialized = SlotIdx::new(0);
        let output = SlotIdx::new(1);
        let list_id = store
            .insert_list(vec![SlotValue::I64(10)].into_boxed_slice())
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
        run.write_slot(materialized, SlotValue::List(list_id))
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;

        let result = for_each_join(&mut run, materialized, Some(output), None, StepIdx::ZERO);
        proptest::prop_assert_eq!(
            result,
            Err(EngineError::MissingNextStep {
                step: StepIdx::ZERO
            })
        );
        proptest::prop_assert_eq!(
            run.read_slot(output),
            Err(EngineError::SlotUninitialized { slot: output })
        );
        Ok(())
    }
}
