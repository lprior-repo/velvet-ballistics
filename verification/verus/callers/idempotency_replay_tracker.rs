const CALLS: [&str; 6] = ["may_issue_again", "invocation_kernel::settled", "invocation_kernel::continues", "invocation_kernel::dispatches", "look_back", "attempt_follows"];

#[path = "crates/vb_storage/src/recovery/retry_authority.rs"]
mod retry_authority {
impl ActionReplayTracker {
    pub(crate) fn observe_new_invocation(
        &mut self,
        prefix: &[crate::JournalEvent],
        event: &crate::JournalEvent,
        plan: Option<&vb_core::CompiledWorkflow>,
    ) {
        let (Some(plan), crate::JournalEvent::ActionScheduledTicket { ticket, .. }) = (plan, event)
        else {
            return;
        };
        let key = (ticket.action, ticket.step);
        let Some(old) = self.scheduled_tickets.get(&key) else {
            return;
        };
        if invocation_kernel::may_issue_again(
            self.is_settled(key, old.ticket),
            continues_schedule(old, prefix.last(), event),
            dispatches(plan, *ticket, old),
            crossed_loop(prefix, plan, old.ticket),
        ) {
            self.completed.remove(&key);
            self.failed.remove(&key);
            self.completed_envelopes.remove(&key);
            self.scheduled_tickets.remove(&key);
        }
    }

    pub(crate) const fn attempt_follows(last: u16, offered: u16, new_call: bool) -> bool {
        invocation_kernel::attempt_follows(last, offered, new_call)
    }

    fn is_settled(&self, key: (ActionId, StepIdx), old: ActionTicket) -> bool {
        invocation_kernel::settled(
            self.failed.contains(&key),
            self.completed.contains(&key),
            self.retry_attempts.contains_key(&key),
            self.completed_envelopes
                .get(&key)
                .is_some_and(|end| end.ticket == old),
        )
    }

}
}

#[path = "crates/vb_storage/src/recovery/retry_authority.rs"]
mod retry_authority {
fn continues_schedule(
    old: &ActionScheduleEvidence,
    previous: Option<&crate::JournalEvent>,
    event: &crate::JournalEvent,
) -> bool {
    let (
        Some(crate::JournalEvent::StepStarted {
            run,
            step,
            attempt,
            seq: start,
        }),
        crate::JournalEvent::ActionScheduledTicket {
            run: scheduled_run,
            seq,
            ticket,
            input,
            output,
            action_abi_digest,
        },
    ) = (previous, event)
    else {
        return false;
    };
    invocation_kernel::continues(
        invocation_kernel::Start {
            run: run.get(),
            step: step.get(),
            run_attempt: *attempt,
            row: start.get(),
        },
        seq.get(),
        schedule(*ticket),
        schedule(old.ticket),
        *scheduled_run == *run
            && old.input == *input
            && old.output == *output
            && old.action_abi_digest == *action_abi_digest,
    )
}

fn schedule(ticket: ActionTicket) -> invocation_kernel::Schedule {
    invocation_kernel::Schedule {
        run: ticket.run.get(),
        step: ticket.step.get(),
        run_attempt: ticket.run_attempt,
        attempt: ticket.attempt,
        capacity: ticket.capacity,
        sequence: ticket.seq.get(),
    }
}

fn dispatches(
    plan: &vb_core::CompiledWorkflow,
    ticket: ActionTicket,
    old: &ActionScheduleEvidence,
) -> bool {
    let Some(node) = plan.node(ticket.step) else {
        return false;
    };
    let vb_core::CompiledNodeKind::Do { action, input } = node.kind else {
        return false;
    };
    invocation_kernel::dispatches(
        vb_core::action::action_ticket_has_valid_key(ticket),
        action == ticket.action,
        input == old.input,
        node.output.slot() == Some(old.output),
    )
}

fn crossed_loop(
    history: &[crate::JournalEvent],
    plan: &vb_core::CompiledWorkflow,
    previous: ActionTicket,
) -> bool {
    let mut search = invocation_kernel::Search {
        crossed: false,
        next_start: None,
    };
    for event in history.iter().rev() {
        match invocation_kernel::look_back(
            search,
            row(event, plan, previous),
            previous.step.get(),
            previous.run_attempt,
        ) {
            invocation_kernel::Look::Further(next) => search = next,
            invocation_kernel::Look::Decided(crossed) => return crossed,
        }
    }
    false
}

fn row(
    event: &crate::JournalEvent,
    plan: &vb_core::CompiledWorkflow,
    previous: ActionTicket,
) -> invocation_kernel::Row {
    use crate::JournalEvent as E;
    use invocation_kernel::Row;
    match event {
        E::ActionCompletedEnvelope { ticket, .. } if ticket.step == previous.step => Row::Ended {
            same_ticket: *ticket == previous,
        },
        E::ActionFailedEvent { step, attempt, .. } if *step == previous.step => Row::Ended {
            same_ticket: *attempt == previous.attempt,
        },
        E::StepStarted { step, attempt, .. } => Row::Started {
            step: step.get(),
            run_attempt: *attempt,
        },
        E::StepSucceeded { step, .. } => {
            plan.loop_region(*step)
                .map_or(Row::Other, |region| Row::LoopControl {
                    body: region.body().get(),
                    control: region.control().get(),
                })
        }
        _ => Row::Other,
    }
}

}

#[path = "crates/vb_storage/src/recovery/complete_scalar/action_retry/authority.rs"]
mod authority {
impl Driver<'_> {
    pub(in crate::recovery::complete_scalar) fn validate_retry_schedule(
        &mut self,
        ticket: ActionTicket,
    ) -> RecoveryResult<()> {
        let index = ticket.step.as_usize();
        let accepted = match self.retry_ticket.take() {
            Some(expected) => expected == ticket,
            None => self.is_next_call(ticket),
        };
        if !accepted {
            return Err(invalid(
                ticket.step,
                "action retry schedule lacks selected authority",
            ));
        }
        let (Some(attempt), Some(call)) = (
            self.issued_action_attempts.get_mut(index),
            self.issued_action_calls.get_mut(index),
        ) else {
            return Err(invalid(ticket.step, "issued action attempt index missing"));
        };
        *attempt = ticket.attempt;
        *call = ticket.seq.get();
        Ok(())
    }

    fn is_next_call(&self, ticket: ActionTicket) -> bool {
        let index = ticket.step.as_usize();
        let (Some(attempt), Some(call)) = (
            self.issued_action_attempts.get(index),
            self.issued_action_calls.get(index),
        ) else {
            return false;
        };
        let sequence = ticket.seq.get();
        let new_call = sequence > *call && sequence == self.frame.executed();
        ActionReplayTracker::attempt_follows(*attempt, ticket.attempt, new_call)
    }

}

}

