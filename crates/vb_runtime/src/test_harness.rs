#![cfg(test)]
#![forbid(unsafe_code)]

use vb_core::frame::RunFrame;
use vb_core::ids::{RunId, SlotIdx, StepIdx};
use vb_core::value::SlotValue;
use vb_core::value_store::ValueStore;

pub(crate) fn fresh_frame(
    step_count: u16,
    slot_count: u16,
) -> Result<RunFrame, proptest::test_runner::TestCaseError> {
    Ok(RunFrame::new(
        RunId::new(1),
        StepIdx::ZERO,
        step_count,
        slot_count,
    )?)
}

pub(crate) fn list_in_slot(
    run: &mut RunFrame,
    store: &mut ValueStore,
    slot: SlotIdx,
    items: Vec<SlotValue>,
) -> proptest::test_runner::TestCaseResult {
    let id = store.insert_list(items.into_boxed_slice())?;
    run.write_slot(slot, SlotValue::List(id))?;
    Ok(())
}

pub(crate) fn iterator_state_in_slot(
    run: &mut RunFrame,
    store: &mut ValueStore,
    slot: SlotIdx,
    items: Vec<SlotValue>,
    cursor: usize,
) -> Result<vb_core::ids::ListId, proptest::test_runner::TestCaseError> {
    let source_id = store.insert_list(items.into_boxed_slice())?;
    let state_id = store.insert_list(
        vec![
            SlotValue::I64(source_id.get() as i64),
            SlotValue::I64(cursor as i64),
        ]
        .into_boxed_slice(),
    )?;
    run.write_slot(slot, SlotValue::List(state_id))?;
    Ok(source_id)
}
