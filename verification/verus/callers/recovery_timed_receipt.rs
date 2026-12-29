const CALLS: [&str; 2] = ["refusal::timed", "refusal::answer_matches"];

#[path = "crates/vb_storage/src/recovery/replay/summary/hydrate/receipts/evidence.rs"]
mod evidence {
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

}
