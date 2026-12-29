use std::collections::{HashMap, HashSet};

use vb_core::replay::ReplaySuspensionOutcome as Outcome;
use vb_core::workflow::CompiledNode;
use vb_core::{ActionId, CompiledNodeKind as K, CompiledWorkflow, StepIdx};

use crate::recovery::types::RecoveredStepState;
use crate::{EventSeq, JournalEvent as E};

use super::{FrameSeedAccumulator, RecoveredSlotEntry, recoverable_slot_value};

mod evidence;
use evidence::{answer_receipt, failure_handler, is_timed_ask, is_timed_wait, routes_wait_failure};

#[derive(Default)]
pub(in crate::recovery::replay::summary) struct SuspensionReceipts {
    outcomes: HashMap<StepIdx, Receipt>,
    ask_timeouts: HashMap<StepIdx, EventSeq>,
}

#[derive(Clone, Copy)]
enum Receipt {
    Answer(RecoveredSlotEntry),
    WaitResolved {
        seq: EventSeq,
    },
    Failure {
        seq: EventSeq,
        action: ActionId,
        handler: StepIdx,
    },
    WaitFailure {
        seq: EventSeq,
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
        let mut following = events.iter();
        while let Some(event) = following.next() {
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
            scan.apply(event, previous, following.as_slice(), plan);
            previous = Some(event);
        }
        scan.receipts
    }

    pub(in crate::recovery::replay::summary) fn resolved_timer(
        &self,
        step: StepIdx,
        at: EventSeq,
    ) -> bool {
        matches!(self.outcomes.get(&step), Some(Receipt::WaitResolved { seq }) if *seq == at)
    }

    pub(in crate::recovery::replay::summary) fn timed_out_ask(
        &self,
        step: StepIdx,
        at: EventSeq,
    ) -> bool {
        self.ask_timeouts.get(&step) == Some(&at)
    }

    /// Drops captures of an error slot that are older than the failure that wrote it: replay
    /// derives that write itself.
    pub(super) fn discard_captures_before_wait_failures(
        &self,
        plan: &CompiledWorkflow,
        accumulator: &mut FrameSeedAccumulator,
    ) {
        for (step, receipt) in &self.outcomes {
            if let (Receipt::WaitFailure { seq }, Some(node)) = (receipt, plan.node(*step)) {
                discard_stale_error_capture(accumulator, plan.resolved_error_slot(node), *seq);
            }
        }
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
            Receipt::WaitResolved { .. } => Outcome::WaitResolved,
            // Replay fails this wait by itself. If it suspends instead, the history is wrong.
            Receipt::WaitFailure { .. } => return None,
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
    let slot =
        vb_core::engine::find_error_handler_for_failure(plan, step).and_then(|(_, slot)| slot);
    discard_stale_error_capture(accumulator, slot, seq);
}

fn discard_stale_error_capture(
    accumulator: &mut FrameSeedAccumulator,
    slot: Option<vb_core::SlotIdx>,
    seq: EventSeq,
) {
    if let Some(slot) = slot
        && accumulator
            .slot_values
            .get(&slot)
            .is_some_and(|capture| capture.at < seq)
    {
        // The checked failure transition derives its error slot. Earlier
        // captures must not override it.
        accumulator.slot_values.remove(&slot);
    }
}

impl Scan {
    fn apply(&mut self, event: &E, previous: Option<&E>, following: &[E], plan: &CompiledWorkflow) {
        let next = following.first();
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
                self.resolve_wait(*step, event.seq(), *attempt);
            }
            E::AskTimedOutEvent { step, attempt, .. } if is_timed_ask(plan, *step) => {
                self.timeout_ask(*step, event.seq(), *attempt);
            }
            E::ActionFailedEvent {
                step, action, seq, ..
            } => {
                if let Some(handler) = failure_handler(plan, *step, *seq, following) {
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
            E::StepFailed { step, attempt, .. } => {
                self.fail_wait(plan, *step, *attempt, event.seq(), next);
            }
            E::StepSucceeded { .. }
            | E::RunCancelled { .. }
            | E::RunKilled { .. }
            | E::RunFinished { .. }
            | E::RunFailedEvent { .. } => {
                self.active = None;
            }
            _ => {}
        }
    }

    fn fail_wait(
        &mut self,
        plan: &CompiledWorkflow,
        step: StepIdx,
        attempt: u16,
        seq: EventSeq,
        next: Option<&E>,
    ) {
        // Dispatch failures occur before a timer or event wait is scheduled.
        // Wait resolution and a synchronous failure cannot both authorize this visit.
        if self.active.take() == Some((step, Visit::Started))
            && attempt == 1
            && routes_wait_failure(plan, step, seq, next)
        {
            self.receipts
                .outcomes
                .insert(step, Receipt::WaitFailure { seq });
        } else if matches!(
            plan.node(step).map(|node| &node.kind),
            Some(K::WaitUntil { .. } | K::WaitEvent { .. })
        ) {
            self.receipts.outcomes.remove(&step);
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
            self.receipts.ask_timeouts.remove(&step);
        }
    }

    fn schedule(&mut self, step: StepIdx, attempt: u16, visit: Visit) {
        self.active = (self.active.take() == Some((step, Visit::Started)) && attempt == 1)
            .then_some((step, visit));
    }

    fn timeout_ask(&mut self, step: StepIdx, seq: EventSeq, attempt: u16) {
        if self.active.take() == Some((step, Visit::Asking)) && attempt == 1 {
            self.receipts.ask_timeouts.insert(step, seq);
        }
    }
    fn resolve_wait(&mut self, step: StepIdx, seq: EventSeq, attempt: u16) {
        if self.active.take() == Some((step, Visit::Waiting)) && attempt == 1 {
            self.receipts
                .outcomes
                .insert(step, Receipt::WaitResolved { seq });
        } else {
            self.receipts.outcomes.remove(&step);
        }
    }
}

#[cfg(test)]
mod rollback;
