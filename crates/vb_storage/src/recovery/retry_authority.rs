use super::{
    ActionReplayTracker, ActionScheduleEvidence, RecoveryError, RecoveryResult,
    action_record_kernel,
};
use crate::retry_timer::RetryTimerV1;
#[path = "invocation_kernel.rs"]
mod invocation_kernel;
#[path = "retry_identity_kernel.rs"]
mod retry_identity_kernel;

use vb_core::{ActionId, ActionTicket, SlotIdx, StepIdx, WorkflowDigest};

fn identity(
    ticket: &ActionTicket,
    input: SlotIdx,
    output: SlotIdx,
) -> retry_identity_kernel::Identity {
    retry_identity_kernel::Identity {
        run: ticket.run.get(),
        incarnation: ticket.run_attempt,
        capacity: ticket.capacity,
        sequence: ticket.seq.get(),
        key: ticket.idempotency_key,
        fence: ticket.fencing_token,
        input: input.get(),
        output: output.get(),
    }
}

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

    /// The last invocation of this step is over: it completed, or it failed with
    /// no retry outstanding.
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

    pub(crate) fn authorize_retry(&mut self, timer: &RetryTimerV1) -> RecoveryResult<()> {
        timer.validate().map_err(|_| invalid(timer.failed_ticket))?;
        let ticket = timer.failed_ticket;
        let key = (ticket.action, ticket.step);
        if !action_record_kernel::may_grant_retry(
            self.failed.contains(&key),
            self.completed.contains(&key),
            action_record_kernel::compare(
                self.scheduled_tickets
                    .get(&key)
                    .map(|old| old.ticket == ticket),
            ),
            self.retry_attempts.contains_key(&key),
        ) {
            return Err(invalid(ticket));
        }
        self.retry_attempts.insert(key, timer.next_attempt);
        Ok(())
    }

    pub(crate) fn consume_retry(
        &mut self,
        ticket: ActionTicket,
        input: SlotIdx,
        output: SlotIdx,
        abi: WorkflowDigest,
    ) -> RecoveryResult<()> {
        let key = (ticket.action, ticket.step);
        let Some(next) = self.retry_attempts.get(&key).copied() else {
            return Ok(());
        };
        let old = self
            .scheduled_tickets
            .get(&key)
            .ok_or_else(|| invalid(ticket))?;
        if !retry_identity_kernel::accepts(
            self.failed.contains(&key),
            self.completed.contains(&key),
            ticket.attempt,
            next,
            identity(&ticket, input, output),
            identity(&old.ticket, old.input, old.output),
            old.action_abi_digest == abi,
        ) || !vb_core::action::action_ticket_has_valid_key(ticket)
        {
            return Err(invalid(ticket));
        }
        self.retry_attempts.remove(&key);
        self.failed.remove(&key);
        self.scheduled_tickets.remove(&key);
        Ok(())
    }
}

fn immediate_restart(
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

/// The next pass of a loop schedules the same step again with a later sequence
/// number, starting from the first attempt or, in older journals, the one reached.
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

/// Whether a loop around the step went back to its body since the step's last
/// invocation ended.
fn crossed_loop(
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

fn invalid(ticket: ActionTicket) -> RecoveryError {
    RecoveryError::ReplayDivergence {
        step: ticket.step,
        detail: "invalid durable retry authority".into(),
    }
}
