const CALLS: [&str; 3] = ["evidence_route::iteration", "evidence_route::emit", "evidence_route::local"];

#[path = "crates/vb_runtime/src/engine/drive/actions.rs"]
mod actions {
pub(crate) fn emit_slot_evidence(
    run: &RunFrame,
    evidence: &mut EvidenceCollector,
    collect_states: &CollectStates,
    node: &CompiledNode,
    drive_state: &mut DriveState,
) -> RuntimeEngineResult<()> {
    if skips_slot_evidence(node)
        || reduce_evidence::reduce_evidence(run, evidence, node, drive_state)?.is_some()
        || loop_control_evidence::loop_control_evidence(run, evidence, node, drive_state)?.is_some()
    {
        return Ok(());
    }
    if let Some(target) = collect_evidence_target(node) {
        emit_collect_slot_evidence(run, evidence, collect_states, target, drive_state)?;
    } else if let Some(slot) = node.output.slot() {
        emit_plain_slot_evidence(run, evidence, slot, drive_state)?;
    }
    Ok(())
}

fn skips_slot_evidence(node: &CompiledNode) -> bool {
    !crate::engine::drive::evidence_route::local(
        matches!(node.kind, CompiledNodeKind::Do { .. }),
        matches!(node.kind, CompiledNodeKind::Ask { .. }),
    )
}

fn collect_evidence_target(node: &CompiledNode) -> Option<CollectEvidenceTarget> {
    match &node.kind {
        CompiledNodeKind::CollectStart { source, .. } => Some(CollectEvidenceTarget::Pagination {
            slot: match node.output.slot() {
                Some(output) => output,
                None => *source,
            },
        }),
        CompiledNodeKind::CollectNext { collector_slot, .. } => {
            Some(CollectEvidenceTarget::Pagination {
                slot: *collector_slot,
            })
        }
        CompiledNodeKind::CollectFinish { collector_slot, .. } => {
            Some(CollectEvidenceTarget::Finalization {
                slot: match node.output.slot() {
                    Some(output) => output,
                    None => *collector_slot,
                },
                collector_slot: *collector_slot,
            })
        }
        _ => None,
    }
}

}

#[path = "crates/vb_runtime/src/engine/drive/actions.rs"]
mod actions {
impl CollectEvidenceTarget {
    fn frame_extra(
        self,
        run_id: RunId,
        collect_states: &CollectStates,
    ) -> Option<CollectFrameExtra> {
        match self {
            Self::Pagination { slot } => collect_states
                .capture_state(run_id, slot)
                .map(CollectFrameExtra::Pagination),
            Self::Finalization { collector_slot, .. } => Some(CollectFrameExtra::Finalization {
                run_id,
                collector_slot,
            }),
        }
    }

}
}

#[path = "crates/vb_runtime/src/engine/drive/reduce_evidence.rs"]
mod reduce_evidence {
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

}

#[path = "crates/vb_runtime/src/engine/drive/loop_control_evidence.rs"]
mod loop_control_evidence {
fn classify_for_each(
    run: &RunFrame,
    node: &CompiledNode,
    iterator: SlotIdx,
    body: StepIdx,
    done: StepIdx,
) -> RuntimeEngineResult<[Option<SlotIdx>; 3]> {
    match crate::engine::drive::evidence_route::iteration(run.pc() == done, run.pc() == body) {
        Some(false) => Ok([None, None, None]),
        Some(true) => Ok([node.output.slot(), Some(iterator), None]),
        None => Err(RuntimeEngineError::Core(
            EngineError::InvalidCompiledWorkflow {
                reason: "loop evidence destination mismatch",
            },
        )),
    }
}

pub(super) fn loop_control_evidence(
    run: &RunFrame,
    evidence: &mut EvidenceCollector,
    node: &CompiledNode,
    drive_state: &mut DriveState,
) -> RuntimeEngineResult<Option<()>> {
    let slots = match &node.kind {
        CompiledNodeKind::ForEachNext {
            iterator_slot,
            body,
            done,
            ..
        } => classify_for_each(run, node, *iterator_slot, *body, *done)?,
        CompiledNodeKind::RepeatCheck { attempt_slot, .. } => [Some(*attempt_slot), None, None],
        _ => return Ok(None),
    };
    emit_distinct(run, evidence, drive_state, &slots)?;
    Ok(Some(()))
}

}
