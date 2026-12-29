use super::{E, Receipt, RecoveredSlotEntry, recoverable_slot_value};
use crate::EventSeq;
use vb_core::{CompiledNodeKind as K, CompiledWorkflow, Deadline, StepIdx};

mod refusal;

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
        attempt,
        ..
    } = previous?
    else {
        return None;
    };
    if !refusal::answer_matches(
        *attempt,
        step.get(),
        succeeded.get(),
        answer.get(),
        slot.get(),
        output.get(),
        (write_seq.get(), seq.get(), success_seq.get()),
    ) {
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
    following: &[E],
) -> Option<StepIdx> {
    let E::StepStarted {
        step: started,
        attempt: 1,
        ..
    } = decision_after(seq, following)?
    else {
        return None;
    };
    if !matches!(plan.node(step)?.kind, K::Do { .. }) || step == *started {
        return None;
    }
    let (handler, _) = vb_core::engine::find_error_handler_for_failure(plan, step)?;
    (handler == *started).then_some(handler)
}

/// The row that decides about a failure. A server that died before it took the decision
/// leaves the rows of its next start in between.
fn decision_after(mut seq: EventSeq, following: &[E]) -> Option<&E> {
    for event in following {
        if !adjacent(seq, event.seq()) {
            return None;
        }
        if !crate::recovery::complete_scalar::keeps_position(event) {
            return Some(event);
        }
        seq = event.seq();
    }
    None
}

pub(super) fn routes_wait_failure(
    plan: &CompiledWorkflow,
    step: StepIdx,
    failed_at: EventSeq,
    next: Option<&E>,
) -> bool {
    let handler = plan
        .node(step)
        .filter(|node| matches!(node.kind, K::WaitUntil { .. } | K::WaitEvent { .. }))
        .and_then(|node| node.routing.error.handler());
    matches!(next, Some(E::StepStarted { step: started, attempt: 1, seq, .. })
        if Some(*started) == handler && adjacent(failed_at, *seq))
}

fn suspension(plan: &CompiledWorkflow, step: StepIdx) -> refusal::Suspension {
    use refusal::Suspension;
    match plan.node(step).map(|node| &node.kind) {
        Some(K::WaitUntil { .. }) => Suspension::Until,
        Some(K::WaitEvent { timeout_slot, .. }) => {
            Suspension::Event(matches!(timeout_slot, Deadline::Slot(_)))
        }
        Some(K::Ask { timeout_slot, .. }) => {
            Suspension::Ask(matches!(timeout_slot, Deadline::Slot(_)))
        }
        _ => Suspension::Other,
    }
}

pub(super) fn is_timed_wait(plan: &CompiledWorkflow, step: StepIdx) -> bool {
    refusal::timed(suspension(plan, step), false)
}

pub(super) fn is_timed_ask(plan: &CompiledWorkflow, step: StepIdx) -> bool {
    refusal::timed(suspension(plan, step), true)
}

fn adjacent(before: EventSeq, after: EventSeq) -> bool {
    before.get().checked_add(1) == Some(after.get())
}

#[cfg(test)]
mod tests;
