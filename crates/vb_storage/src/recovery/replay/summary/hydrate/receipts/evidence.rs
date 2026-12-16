use super::{E, Receipt, RecoveredSlotEntry, recoverable_slot_value};
use crate::EventSeq;
use vb_core::{CompiledNodeKind as K, CompiledWorkflow, Deadline, StepIdx};

pub(super) fn answer_receipt(
    plan: &CompiledWorkflow,
    step: StepIdx,
    seq: EventSeq,
    previous: Option<&E>,
    next: Option<&E>,
) -> Option<Receipt> {
    let K::Ask { .. } = plan.node(step)?.kind else {
        return None;
    };
    let resume = plan.node(plan.node(step)?.routing.next.step()?)?;
    let K::AskResume { answer } = resume.kind else {
        return None;
    };
    let E::StepSucceeded {
        step: succeeded,
        output,
        seq: success_seq,
        ..
    } = next?
    else {
        return None;
    };
    let E::SlotWrittenEvent {
        slot,
        seq: write_seq,
        value: Some(bytes),
        extra: Some(extra),
        attempt: 1,
        ..
    } = previous?
    else {
        return None;
    };
    if *succeeded != step
        || *slot != answer
        || *output != answer
        || !adjacent(*write_seq, seq)
        || !adjacent(seq, *success_seq)
    {
        return None;
    }
    let value = crate::recovery::hydrate_support::decode_postcard_exact(bytes).ok()?;
    let crate::slot_extra::DecodedSlotWrittenExtra::Envelope(envelope) =
        crate::slot_extra::decode_slot_written_extra(extra).ok()?
    else {
        return None;
    };
    recoverable_slot_value(value).then_some(Receipt::Answer(RecoveredSlotEntry {
        slot: answer,
        value,
        taint: envelope.taint,
    }))
}

pub(super) fn failure_handler(
    plan: &CompiledWorkflow,
    step: StepIdx,
    seq: EventSeq,
    next: Option<&E>,
) -> Option<StepIdx> {
    let E::StepStarted {
        step: started,
        attempt: 1,
        seq: started_seq,
        ..
    } = next?
    else {
        return None;
    };
    if !matches!(plan.node(step)?.kind, K::Do { .. })
        || step == *started
        || !adjacent(seq, *started_seq)
    {
        return None;
    }
    let (handler, _) = vb_core::engine::find_error_handler_for_failure(plan, step)?;
    (handler == *started).then_some(handler)
}

pub(super) fn wait_failure_handler(
    plan: &CompiledWorkflow,
    step: StepIdx,
    failed_at: EventSeq,
    next: Option<&E>,
) -> Option<StepIdx> {
    let node = plan.node(step)?;
    if !matches!(node.kind, K::WaitUntil { .. } | K::WaitEvent { .. }) {
        return None;
    }
    let handler = node.routing.error.handler()?;
    matches!(next?, E::StepStarted { step: started, attempt: 1, seq, .. }
        if *started == handler && adjacent(failed_at, *seq))
    .then_some(handler)
}

pub(super) fn is_timed_wait(plan: &CompiledWorkflow, step: StepIdx) -> bool {
    matches!(
        plan.node(step).map(|node| &node.kind),
        Some(
            K::WaitUntil { .. }
                | K::WaitEvent {
                    timeout_slot: Deadline::Slot(_),
                    ..
                }
        )
    )
}

pub(super) fn is_timed_ask(plan: &CompiledWorkflow, step: StepIdx) -> bool {
    matches!(
        plan.node(step).map(|node| &node.kind),
        Some(K::Ask {
            timeout_slot: Deadline::Slot(_),
            ..
        })
    )
}

fn adjacent(before: EventSeq, after: EventSeq) -> bool {
    before.get().checked_add(1) == Some(after.get())
}
