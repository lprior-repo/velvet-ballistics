use std::collections::{HashMap, HashSet};

use vb_core::replay::ReplaySuspensionOutcome as Outcome;
use vb_core::workflow::CompiledNode;
use vb_core::{ActionId, CompiledNodeKind as K, CompiledWorkflow, Deadline, StepIdx};

use crate::recovery::types::RecoveredStepState;
use crate::{EventSeq, JournalEvent as E};

use super::{FrameSeedAccumulator, RecoveredSlotEntry, recoverable_slot_value};

#[derive(Default)]
pub(in crate::recovery::replay::summary) struct SuspensionReceipts {
    outcomes: HashMap<StepIdx, Receipt>,
}

#[derive(Clone, Copy)]
enum Receipt {
    Answer(RecoveredSlotEntry),
    Timer {
        seq: EventSeq,
        outcome: Outcome,
    },
    Failure {
        seq: EventSeq,
        action: ActionId,
        handler: StepIdx,
    },
}

#[derive(Default)]
struct Scan {
    // Summary replay is keyed by step, not activation. Never bind a receipt
    // from a later visit to the first visit of the same suspension.
    visited: HashSet<StepIdx>,
    active: Option<(StepIdx, Visit)>,
    receipts: SuspensionReceipts,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Visit {
    Started,
    Asking,
    Waiting,
}

impl SuspensionReceipts {
    pub(in crate::recovery::replay::summary) fn from_events(
        events: &[E],
        plan: &CompiledWorkflow,
    ) -> Self {
        let mut scan = Scan::default();
        let mut previous = None;
        for (event, next) in events
            .iter()
            .zip(events.iter().skip(1).map(Some).chain([None]))
        {
            // New receipts are only used on the first run attempt and for
            // strictly ordered rows. Older summary handling remains separate.
            if previous.is_some_and(|prior: &E| prior.seq() >= event.seq())
                || matches!(
                    event,
                    E::RunRetried { .. }
                        | E::RetryCheckpoint { .. }
                        | E::StepStarted { attempt: 2.., .. }
                )
            {
                return Self::default();
            }
            scan.apply(event, previous, next, plan);
            previous = Some(event);
        }
        scan.receipts
    }

    pub(in crate::recovery::replay::summary) fn resolved_timer(
        &self,
        step: StepIdx,
        at: EventSeq,
    ) -> bool {
        matches!(self.outcomes.get(&step), Some(Receipt::Timer { seq, .. }) if *seq == at)
    }

    pub(super) fn take(
        &mut self,
        node: &CompiledNode,
        plan: &CompiledWorkflow,
        accumulator: &mut FrameSeedAccumulator,
    ) -> Option<Outcome> {
        Some(match self.outcomes.remove(&node.id)? {
            Receipt::Answer(entry) => Outcome::AskAnswered {
                slot: entry.slot,
                value: entry.value,
                taint: entry.taint,
            },
            Receipt::Timer { outcome, .. } => outcome,
            Receipt::Failure {
                seq,
                action,
                handler,
            } => {
                let K::Do {
                    action: expected,
                    input,
                } = node.kind
                else {
                    return None;
                };
                let output = node.output.slot()?;
                let tracker = &accumulator.action_tracker;
                if action != expected
                    || !tracker.has_failed(action, node.id)
                    || tracker.scheduled_slots(action, node.id) != Some((input, output))
                {
                    return None;
                }
                restore_failure(plan, accumulator, node.id, seq);
                Outcome::ActionFailed { handler }
            }
        })
    }
}

fn restore_failure(
    plan: &CompiledWorkflow,
    accumulator: &mut FrameSeedAccumulator,
    step: StepIdx,
    seq: EventSeq,
) {
    if let Some(state @ RecoveredStepState::Running) = accumulator.step_states.get_mut(&step) {
        *state = RecoveredStepState::Failed;
    }
    if let Some((_, Some(slot))) = vb_core::engine::find_error_handler_for_failure(plan, step)
        && accumulator
            .slot_values
            .get(&slot)
            .is_some_and(|capture| capture.at < seq)
    {
        // The action failure writes its error slot in memory. A capture from
        // before that transition must not override replay's derived value.
        accumulator.slot_values.remove(&slot);
    }
}

impl Scan {
    fn apply(
        &mut self,
        event: &E,
        previous: Option<&E>,
        next: Option<&E>,
        plan: &CompiledWorkflow,
    ) {
        match event {
            E::StepStarted { step, attempt, .. } => self.start(plan, *step, *attempt),
            E::AskScheduledEvent { step, attempt, .. } => {
                self.schedule(*step, *attempt, Visit::Asking)
            }
            E::WaitScheduledEvent { step, attempt, .. } => {
                self.schedule(*step, *attempt, Visit::Waiting)
            }
            E::AskAnsweredEvent { step, attempt, .. } => {
                if self.active.take() == Some((*step, Visit::Asking))
                    && *attempt == 1
                    && let Some(receipt) = answer_receipt(plan, *step, event.seq(), previous, next)
                {
                    self.receipts.outcomes.insert(*step, receipt);
                }
            }
            E::WaitResolvedEvent { step, attempt, .. } if is_timed_wait(plan, *step) => {
                self.resolve_timer(
                    *step,
                    event.seq(),
                    *attempt,
                    Visit::Waiting,
                    Outcome::WaitResolved,
                );
            }
            E::AskTimedOutEvent { step, attempt, .. } if is_timed_ask(plan, *step) => {
                self.resolve_timer(
                    *step,
                    event.seq(),
                    *attempt,
                    Visit::Asking,
                    Outcome::AskTimedOut,
                );
            }
            E::ActionFailedEvent {
                step, action, seq, ..
            } => {
                if let Some(handler) = failure_handler(plan, *step, *seq, next) {
                    self.receipts.outcomes.insert(
                        *step,
                        Receipt::Failure {
                            seq: *seq,
                            action: *action,
                            handler,
                        },
                    );
                }
            }
            E::StepFailed { .. }
            | E::StepSucceeded { .. }
            | E::RunCancelled { .. }
            | E::RunKilled { .. }
            | E::RunFinished { .. }
            | E::RunFailedEvent { .. } => {
                self.active = None;
            }
            _ => {}
        }
    }

    fn start(&mut self, plan: &CompiledWorkflow, step: StepIdx, attempt: u16) {
        self.active = None;
        if !matches!(
            plan.node(step).map(|node| &node.kind),
            Some(K::Ask { .. } | K::WaitUntil { .. } | K::WaitEvent { .. })
        ) {
            return;
        }
        if self.visited.insert(step) && attempt == 1 {
            self.active = Some((step, Visit::Started));
        } else {
            self.receipts.outcomes.remove(&step);
        }
    }

    fn schedule(&mut self, step: StepIdx, attempt: u16, visit: Visit) {
        self.active = (self.active.take() == Some((step, Visit::Started)) && attempt == 1)
            .then_some((step, visit));
    }

    fn resolve_timer(
        &mut self,
        step: StepIdx,
        seq: EventSeq,
        attempt: u16,
        visit: Visit,
        outcome: Outcome,
    ) {
        if self.active.take() == Some((step, visit)) && attempt == 1 {
            self.receipts
                .outcomes
                .insert(step, Receipt::Timer { seq, outcome });
        } else {
            self.receipts.outcomes.remove(&step);
        }
    }
}

fn answer_receipt(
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

fn failure_handler(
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

fn is_timed_wait(plan: &CompiledWorkflow, step: StepIdx) -> bool {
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

fn is_timed_ask(plan: &CompiledWorkflow, step: StepIdx) -> bool {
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
