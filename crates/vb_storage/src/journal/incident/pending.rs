use super::{JournalEvent as E, SideEffect, SideEffectCertainty};
use std::collections::BTreeMap;
use vb_core::{ActionId, ActionTicket, RunId, StepIdx};

// Recovery holds one outstanding ticket per action of a step. Borrow tickets
// for matching only, never include them or their payloads in the report.
type Outstanding<'a> = BTreeMap<(StepIdx, ActionId), &'a ActionTicket>;

#[derive(Default)]
pub(super) struct Pending<'a>(BTreeMap<RunId, Outstanding<'a>>);

impl<'a> Pending<'a> {
    pub(super) fn observe(&mut self, row: &'a E, effects: &mut Vec<SideEffect>) {
        match row {
            E::ActionScheduledTicket { ticket, .. } => {
                self.0
                    .entry(ticket.run)
                    .or_default()
                    .insert((ticket.step, ticket.action), ticket);
            }
            E::ActionCompletedEnvelope { ticket, .. } | E::ActionAbandoned { ticket, .. } => {
                self.resolve(ticket.run, ticket.step, ticket.action, |held| {
                    held == ticket
                });
            }
            E::ActionCompletedEvent {
                run,
                step,
                action,
                attempt,
                ..
            }
            | E::ActionFailedEvent {
                run,
                step,
                action,
                attempt,
                ..
            } => {
                self.resolve(*run, *step, *action, |held| held.attempt == *attempt);
            }
            E::RunFailedEvent { run, .. }
            | E::RunCancelled { run, .. }
            | E::RunKilled { run, .. }
            | E::RunFinished { run, .. } => self.finish(*run, effects),
            _ => {}
        }
    }

    fn resolve(
        &mut self,
        run: RunId,
        step: StepIdx,
        action: ActionId,
        matches: impl FnOnce(&ActionTicket) -> bool,
    ) {
        if let Some(pending) = self.0.get_mut(&run)
            && pending
                .get(&(step, action))
                .is_some_and(|held| matches(held))
        {
            pending.remove(&(step, action));
        }
    }

    fn finish(&mut self, run: RunId, effects: &mut Vec<SideEffect>) {
        let Some(pending) = self.0.remove(&run) else {
            return;
        };
        let mut tickets: Vec<_> = pending.into_values().collect();
        tickets.sort_by_key(|ticket| ticket.seq.get());
        effects.extend(tickets.into_iter().map(|ticket| SideEffect {
            step: ticket.step.get(),
            action: ticket.action.get(),
            certainty: SideEffectCertainty::Unknown,
        }));
    }
}
