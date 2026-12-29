use super::{
    ActionId, CompiledNodeKind, CompiledWorkflow, EventSeq, HandlerRoute, JournalEvent,
    RecoveryError, RecoveryResult, SlotIdx, StepIdx, is_handler_ask_prefix, started_handler_pc,
};

pub(super) struct FailedActionPrefix<'a> {
    before: &'a [JournalEvent],
    tail: &'a [JournalEvent],
    pub(super) step: StepIdx,
    pub(super) action: ActionId,
    attempt: u16,
    seq: EventSeq,
}

impl<'a> FailedActionPrefix<'a> {
    pub(super) fn parse(events: &'a [JournalEvent]) -> Option<Self> {
        let index = events
            .iter()
            .rposition(|event| matches!(event, JournalEvent::ActionFailedEvent { .. }))?;
        let (before, from_failure) = events.split_at_checked(index)?;
        let (failure, tail) = from_failure.split_first()?;
        let JournalEvent::ActionFailedEvent {
            step,
            action,
            attempt,
            seq,
            ..
        } = *failure
        else {
            return None;
        };
        Some(Self {
            before,
            tail,
            step,
            action,
            attempt,
            seq,
        })
    }

    pub(super) fn handler_pc(
        &self,
        workflow: &CompiledWorkflow,
        route: HandlerRoute,
        current_pc: StepIdx,
    ) -> RecoveryResult<Option<StepIdx>> {
        let pc = started_handler_pc(
            workflow,
            route,
            self.seq,
            self.tail,
            self.run_attempt(workflow),
            current_pc == self.step,
        );
        if pc.is_none() && is_handler_ask_prefix(self.tail, route) {
            return Err(RecoveryError::ReplayDivergence {
                step: self.step,
                detail: "pending Ask does not follow the checked action failure route".into(),
            });
        }
        Ok(pc)
    }

    fn run_attempt(&self, workflow: &CompiledWorkflow) -> Option<u16> {
        let mut rows = self.before.iter().rev();
        let schedule = rows.by_ref().find(|row| self.is_activation_row(row))?;
        match schedule {
            JournalEvent::ActionScheduledTicket {
                ticket,
                input,
                output,
                ..
            } if self.matches_ticket(workflow, ticket, *input, *output) => {
                started_attempt(rows, self.step).filter(|attempt| *attempt == ticket.run_attempt)
            }
            JournalEvent::ActionScheduled { action, .. } if *action == self.action => {
                started_attempt(rows, self.step)
            }
            // Older journals can contain the failed activation without a ticket.
            JournalEvent::StepStarted { attempt, .. } if *attempt != 0 => Some(*attempt),
            _ => None,
        }
    }

    fn is_activation_row(&self, row: &JournalEvent) -> bool {
        match row {
            JournalEvent::ActionScheduledTicket { ticket, .. } => ticket.step == self.step,
            JournalEvent::ActionScheduled { step, .. } | JournalEvent::StepStarted { step, .. } => {
                *step == self.step
            }
            _ => false,
        }
    }

    fn matches_ticket(
        &self,
        workflow: &CompiledWorkflow,
        ticket: &vb_core::ActionTicket,
        input: SlotIdx,
        output: SlotIdx,
    ) -> bool {
        workflow.node(self.step).is_some_and(|node| {
            let expected = match node.kind {
                CompiledNodeKind::Do { input, .. } => Some(input.get()),
                _ => None,
            };
            super::recovery_handler_prefix::ticket_fits(
                (expected, node.output.slot().map(SlotIdx::get)),
                input.get(),
                output.get(),
                (ticket.action.get(), ticket.attempt),
                (self.action.get(), self.attempt),
            )
        })
    }
}

fn started_attempt<'a>(
    mut rows: impl Iterator<Item = &'a JournalEvent>,
    step: StepIdx,
) -> Option<u16> {
    rows.find_map(|row| match row {
        JournalEvent::StepStarted {
            step: started,
            attempt,
            ..
        } if *started == step => Some(*attempt),
        _ => None,
    })
    .filter(|attempt| *attempt != 0)
}
