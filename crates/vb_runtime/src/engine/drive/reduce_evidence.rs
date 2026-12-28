#![forbid(unsafe_code)]

use vb_core::frame::RunFrame;
use vb_core::ids::SlotIdx;
use vb_core::workflow::{CompiledNode, CompiledNodeKind};

use crate::engine::drive::recovery::DriveState;
use crate::engine::types::{EvidenceCollector, RuntimeEngineError, RuntimeEngineResult};

fn classify_reduce_node(run: &RunFrame, node: &CompiledNode) -> Option<[Option<SlotIdx>; 3]> {
    match &node.kind {
        CompiledNodeKind::ReduceStart {
            input,
            accumulator,
            initial: _,
            body,
            done,
            ..
        } => classify_reduce_start(run, node, *input, *accumulator, *body, *done),
        CompiledNodeKind::ReduceNext {
            iterator_slot,
            body,
            done,
            ..
        } => classify_reduce_next(run, node, *iterator_slot, *body, *done),
        _ => None,
    }
}

pub(super) fn reduce_evidence(
    run: &RunFrame,
    evidence: &mut EvidenceCollector,
    node: &CompiledNode,
    drive_state: &mut DriveState,
) -> RuntimeEngineResult<Option<()>> {
    let slots = classify_reduce_node(run, node);
    let Some(slots) = slots else {
        return Ok(None);
    };
    emit_distinct(run, evidence, drive_state, &slots)?;
    Ok(Some(()))
}

fn classify_reduce_start(
    run: &RunFrame,
    node: &CompiledNode,
    input: SlotIdx,
    accumulator: SlotIdx,
    body: vb_core::ids::StepIdx,
    done: vb_core::ids::StepIdx,
) -> Option<[Option<SlotIdx>; 3]> {
    match crate::engine::drive::evidence_route::iteration(run.pc() == done, run.pc() == body) {
        Some(false) => Some([Some(accumulator), None, None]),
        Some(true) => Some([Some(accumulator), Some(input), node.output.slot()]),
        None => None,
    }
}

fn classify_reduce_next(
    run: &RunFrame,
    node: &CompiledNode,
    iterator_slot: SlotIdx,
    body: vb_core::ids::StepIdx,
    done: vb_core::ids::StepIdx,
) -> Option<[Option<SlotIdx>; 3]> {
    match crate::engine::drive::evidence_route::iteration(run.pc() == done, run.pc() == body) {
        Some(false) => Some([None, None, None]),
        Some(true) => Some([node.output.slot(), Some(iterator_slot), None]),
        None => None,
    }
}

pub(super) fn emit_distinct(
    run: &RunFrame,
    evidence: &mut EvidenceCollector,
    drive_state: &mut DriveState,
    slots: &[Option<SlotIdx>; 3],
) -> RuntimeEngineResult<()> {
    for (position, &slot) in slots.iter().enumerate() {
        let earlier_has = slots.iter().take(position).any(|prev| *prev == slot);
        if !crate::engine::drive::evidence_route::emit(slot.is_some(), earlier_has) {
            continue;
        }
        emit_slot(run, evidence, drive_state, slot)?;
    }
    Ok(())
}

fn emit_slot(
    run: &RunFrame,
    evidence: &mut EvidenceCollector,
    drive_state: &mut DriveState,
    slot: Option<SlotIdx>,
) -> RuntimeEngineResult<()> {
    let Some(slot) = slot else {
        return Ok(());
    };
    match run.read_slot(slot) {
        Ok(value) => {
            let taint = run.read_taint(slot).map_err(RuntimeEngineError::Core)?;
            evidence
                .push_slot_written_with_taint(slot, *value, taint)
                .map_err(RuntimeEngineError::Core)?;
        }
        Err(_) => {
            drive_state.record_evidence_gap(slot);
        }
    }
    Ok(())
}
