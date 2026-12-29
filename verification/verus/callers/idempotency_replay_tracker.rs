const CALLS: [&str; 8] = ["may_issue_again", "invocation_kernel::settled", "invocation_kernel::continues", "invocation_kernel::dispatches", "look_back", "attempt_follows", "invocation_kernel::operator_reset", "invocation_kernel::scalar_reset"];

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
        // Grant only the next attempt. consume_retry still verifies the entire
        // schedule identity and ABI before removing the old failed ticket.
        if self.failed.contains(&key)
            && !self.completed.contains(&key)
            && !self.retry_attempts.contains_key(&key)
            && dispatches(plan, *ticket, old)
            && immediate_restart(prefix, plan, old.ticket, *ticket)
        {
            self.retry_attempts.insert(key, ticket.attempt);
            return;
        }
        let (continues, reset) =
            continues_schedule(old, prefix.last(), event, self.failed.contains(&key));
        if invocation_kernel::may_issue_again(
            self.is_settled(key, old.ticket),
            continues || reset,
            dispatches(plan, *ticket, old),
            reset || crossed_loop(prefix, plan, old.ticket),
        ) {
            self.completed.remove(&key);
            self.failed.remove(&key);
            self.completed_envelopes.remove(&key);
            self.scheduled_tickets.remove(&key);
        }
    }

    pub(crate) fn scalar_redrive(epoch: u16, ticket: ActionTicket, last: u16, call: u64) -> bool {
        invocation_kernel::scalar_reset(epoch, schedule(ticket), last, call)
    }

    /// Whether a ticket that no retry was selected for may stand at the attempt `offered`,
    /// behind the last ticket of its step, which stood at `last`.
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
    failed: bool,
) -> (bool, bool) {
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
        return (false, false);
    };
    let same_payload = ticket.action == old.ticket.action
        && *scheduled_run == *run
        && old.input == *input
        && old.output == *output
        && old.action_abi_digest == *action_abi_digest;
    let start = invocation_kernel::Start {
        run: run.get(),
        step: step.get(),
        run_attempt: *attempt,
        row: start.get(),
    };
    let offered = schedule(*ticket);
    let old = schedule(old.ticket);
    (
        invocation_kernel::continues(start, seq.get(), offered, old, same_payload),
        invocation_kernel::operator_reset(start, seq.get(), offered, old, same_payload, failed),
    )
}

fn row(
    event: &crate::JournalEvent,
    before: &[crate::JournalEvent],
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
        E::StepSucceeded { run, step, .. } if *run == previous.run => {
            let Some(region) = plan.loop_region(*step) else {
                return Row::Other;
            };
            // Repeat success alone cannot distinguish exit from a back edge.
            if let Some(vb_core::CompiledNodeKind::RepeatCheck { attempt_slot, .. }) =
                plan.node(*step).map(|node| &node.kind)
            {
                let Some(vb_core::CompiledNodeKind::RepeatStart { max_attempts, .. }) =
                    plan.node(region.start()).map(|node| &node.kind)
                else {
                    return Row::Other;
                };
                if !repeat_continues(before, previous, *step, *attempt_slot, max_attempts.get()) {
                    return Row::Other;
                }
            }
            Row::LoopControl {
                body: region.body().get(),
                control: region.control().get(),
            }
        }
        _ => Row::Other,
    }
}

fn repeat_continues(
    before: &[crate::JournalEvent],
    previous: ActionTicket,
    control: StepIdx,
    counter: SlotIdx,
    bound: u16,
) -> bool {
    use crate::JournalEvent as E;
    let [
        ..,
        E::StepStarted {
            run, step, attempt, ..
        },
        write @ E::SlotWrittenEvent {
            run: owner,
            slot,
            attempt: epoch,
            ..
        },
    ] = before
    else {
        return false;
    };
    if *run != previous.run
        || owner != run
        || *step != control
        || *slot != counter
        || *attempt != previous.run_attempt
        || attempt != epoch
    {
        return false;
    }
    let Ok(Some(vb_core::SlotValue::I64(packed))) = write.slot_value() else {
        return false;
    };
    matches!(vb_core::engine::repeat::decode_repeat_state(packed),
        Ok((max, following)) if max == bound && following > 0 && following < max)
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
            None => self.is_next_call(ticket) || self.is_operator_redrive(ticket),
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

    fn is_operator_redrive(&self, ticket: ActionTicket) -> bool {
        let index = ticket.step.as_usize();
        let (Some(attempt), Some(call)) = (
            self.issued_action_attempts.get(index),
            self.issued_action_calls.get(index),
        ) else {
            return false;
        };
        ActionReplayTracker::scalar_redrive(self.run_attempt(), ticket, *attempt, *call)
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


#[path = "crates/vb_storage/src/recovery/retry_authority/invocation.rs"]
mod invocation_checks {
pub(super) fn immediate_restart(
    prefix: &[crate::JournalEvent],
    plan: &vb_core::CompiledWorkflow,
    old: ActionTicket,
    next: ActionTicket,
) -> bool {
    use crate::JournalEvent as E;
    let Some(policy) = plan.node(old.step).and_then(|node| node.retry) else {
        return false;
    };
    if policy.delay_ms != 0
        || policy.max_attempts != old.capacity
        || vb_core::action::retry::next_attempt(old.attempt, old.attempt, old.capacity)
            != Some(next.attempt)
        || next.fencing_token <= old.fencing_token
    {
        return false;
    }
    // Like the scalar driver, ignore only rows that cannot advance the frame.
    let mut rows = prefix
        .iter()
        .rev()
        .filter(|row| !crate::recovery::complete_scalar::keeps_position(row));
    matches!(rows.next(), Some(E::StepStarted { run, step, attempt, .. })
        if (*run, *step, *attempt) == (old.run, old.step, old.run_attempt))
        && matches!(rows.next(), Some(E::ActionFailedEvent { run, step, action, attempt, .. })
            if (*run, *step, *action, *attempt) == (old.run, old.step, old.action, old.attempt))
}

pub(super) fn schedule(ticket: ActionTicket) -> invocation_kernel::Schedule {
    invocation_kernel::Schedule {
        run: ticket.run.get(),
        step: ticket.step.get(),
        run_attempt: ticket.run_attempt,
        attempt: ticket.attempt,
        capacity: ticket.capacity,
        sequence: ticket.seq.get(),
    }
}

pub(super) fn dispatches(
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

pub(super) fn crossed_loop(
    history: &[crate::JournalEvent],
    plan: &vb_core::CompiledWorkflow,
    previous: ActionTicket,
) -> bool {
    let mut search = invocation_kernel::Search {
        crossed: false,
        next_start: None,
    };
    let mut prefix = history;
    while let Some((event, before)) = prefix.split_last() {
        prefix = before;
        match invocation_kernel::look_back(
            search,
            row(event, before, plan, previous),
            previous.step.get(),
            previous.run_attempt,
        ) {
            invocation_kernel::Look::Further(next) => search = next,
            invocation_kernel::Look::Decided(crossed) => return crossed,
        }
    }
    false
}
}
