use super::*;
use crate::primitives::body_entry::DeferredOwned;
use crate::primitives::iteration::{self, Cursor};

pub(super) fn for_each_start_with_request(
    run: &mut RunFrame,
    store: &mut ValueStore,
    request: ForEachStartRequest,
) -> Result<vb_core::EngineSignal, EngineError> {
    let source = expect_list(*run.read_slot(request.input)?)?;
    let taint = run.read_taint(request.input)?;
    let items = store.list(source)?;
    if items.len() > request.limit.as_usize() {
        return Err(EngineError::IterationLimitExceeded {
            resource: "for_each_limit",
        });
    }
    let slot = require_output(request.output, run.pc())?;
    let first = first_item(source, slot, taint, items);
    let (values, item_taint) = if first.item.is_some() {
        let item_taint =
            vb_core::value::join_taint(taint, store.list_item_with_taint(source, 0)?.1);
        preflight_slot_writes(run, &[request.item_slot, slot], request.body)?;
        (build_iterator_state(source, 1)?, item_taint)
    } else {
        preflight_slot_writes(run, &[slot], request.done)?;
        (empty_list(), taint)
    };
    let state = store.insert_list(values)?;
    publish(run, first, request, state, item_taint)
}

pub(crate) struct First {
    cursor: Cursor,
    item: Option<SlotValue>,
}

pub(crate) fn first_item(
    source: ListId,
    slot: SlotIdx,
    taint: Taint,
    items: &[SlotValue],
) -> First {
    let cursor = Cursor {
        slot,
        taint,
        source,
        index: 0,
        overflow: "for_each cursor overflow",
    };
    First {
        cursor,
        item: cursor.item(items),
    }
}

// Publish only after the preflight and iterator allocation have succeeded.
pub(crate) fn publish(
    run: &mut RunFrame,
    first: First,
    request: ForEachStartRequest,
    state: ListId,
    item_taint: Taint,
) -> Result<vb_core::EngineSignal, EngineError> {
    if let Some(item) = first.item {
        return iteration::publish::<DeferredOwned>(
            run,
            first.cursor,
            request.item_slot,
            request.body,
            item,
            item_taint,
            state,
        );
    }
    run.write_slot_with_taint(
        first.cursor.slot,
        SlotValue::List(state),
        first.cursor.taint,
    )?;
    jump_to(run, request.done)
}
