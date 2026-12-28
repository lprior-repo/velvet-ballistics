#![forbid(unsafe_code)]

use super::body_entry::BodyEntryPolicy;
use super::helpers::{build_iterator_state, jump_to, preflight_slot_writes, require_output};
use vb_core::frame::RunFrame;
use vb_core::ids::{ListId, SlotIdx, StepIdx};
use vb_core::value::{SlotValue, Taint, join_taint};
use vb_core::value_store::ValueStore;
use vb_core::{EngineError, EngineSignal};

#[derive(Clone, Copy)]
pub(crate) struct Cursor {
    pub(crate) slot: SlotIdx,
    pub(crate) taint: Taint,
    pub(crate) source: ListId,
    pub(crate) index: usize,
    pub(crate) overflow: &'static str,
}

pub(crate) enum Visit {
    Done(StepIdx),
    Item(SlotValue),
}

impl Cursor {
    pub(crate) fn visit(self, source: &[SlotValue], done: StepIdx) -> Visit {
        match self.item(source) {
            Some(item) => Visit::Item(item),
            None => Visit::Done(done),
        }
    }

    pub(crate) fn next_index(self) -> Option<usize> {
        self.index.checked_add(1)
    }

    pub(crate) fn item(self, source: &[SlotValue]) -> Option<SlotValue> {
        source.get(self.index).copied()
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Targets {
    pub(crate) output: Option<SlotIdx>,
    pub(crate) body: StepIdx,
    pub(crate) done: StepIdx,
}

pub(super) fn advance<P: BodyEntryPolicy>(
    run: &mut RunFrame,
    store: &mut ValueStore,
    cursor: Cursor,
    targets: Targets,
) -> Result<EngineSignal, EngineError> {
    let plan = select(run, cursor, targets, store.list(cursor.source)?, |index| {
        Ok(store.list_item_with_taint(cursor.source, index)?.1)
    })?;
    commit::<P>(run, plan, |source, next| {
        store.insert_list(build_iterator_state(source, next)?)
    })
}

pub(crate) enum Plan {
    Done(StepIdx),
    Item {
        cursor: Cursor,
        output: SlotIdx,
        body: StepIdx,
        item: SlotValue,
        taint: Taint,
    },
}

pub(crate) fn select(
    run: &RunFrame,
    cursor: Cursor,
    targets: Targets,
    source: &[SlotValue],
    item_taint: impl FnOnce(u32) -> Result<Taint, EngineError>,
) -> Result<Plan, EngineError> {
    let item = match cursor.visit(source, targets.done) {
        Visit::Item(item) => item,
        Visit::Done(done) => return Ok(Plan::Done(done)),
    };
    let output = require_output(targets.output, run.pc())?;
    let index = u32::try_from(cursor.index).map_err(|_| EngineError::AllocationFailed)?;
    let taint = join_taint(cursor.taint, item_taint(index)?);
    Ok(Plan::Item {
        cursor,
        output,
        body: targets.body,
        item,
        taint,
    })
}

// Advancing over an existing item means the index is strictly below a slice
// length. The state allocation must succeed before either slot is written.
pub(crate) fn commit<P: BodyEntryPolicy>(
    run: &mut RunFrame,
    plan: Plan,
    allocate: impl FnOnce(ListId, usize) -> Result<ListId, EngineError>,
) -> Result<EngineSignal, EngineError> {
    let (cursor, output, body, item, taint) = match plan {
        Plan::Done(done) => return jump_to(run, done),
        Plan::Item {
            cursor,
            output,
            body,
            item,
            taint,
        } => (cursor, output, body, item, taint),
    };
    preflight_slot_writes(run, &[output, cursor.slot], body)?;
    let next = cursor
        .next_index()
        .ok_or_else(|| EngineError::InternalInvariantViolation {
            reason: vb_core::InvariantKind::Unknown(cursor.overflow),
        })?;
    let state = allocate(cursor.source, next)?;
    publish::<P>(run, cursor, output, body, item, taint, state)
}

// Allocation and bounds checks precede this shared publication boundary.
pub(crate) fn publish<P: BodyEntryPolicy>(
    run: &mut RunFrame,
    cursor: Cursor,
    output: SlotIdx,
    body: StepIdx,
    item: SlotValue,
    taint: Taint,
    state: ListId,
) -> Result<EngineSignal, EngineError> {
    run.write_slot_with_taint(output, item, taint)?;
    run.write_slot_with_taint(cursor.slot, SlotValue::List(state), cursor.taint)?;
    P::jump(run, body)
}
