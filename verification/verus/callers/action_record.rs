const CALLS: [&str; 4] = ["action_record_kernel::compare", "action_record_kernel::schedule", "action_record_kernel::complete", "may_grant_retry"];

#[path = "crates/vb_storage/src/recovery/types/replay.rs"]
mod replay {
impl ActionReplayTracker {
    pub(crate) fn mark_scheduled_ticket_effect(
        &mut self,
        ticket: ActionTicket,
        input: SlotIdx,
        output: SlotIdx,
        action_abi_digest: WorkflowDigest,
    ) -> RecoveryResult<ActionReplayEffect> {
        let key = (ticket.action, ticket.step);
        self.consume_retry(ticket, input, output, action_abi_digest)?;
        let evidence = ActionScheduleEvidence {
            ticket,
            input,
            output,
            action_abi_digest,
        };
        let held = action_record_kernel::compare(
            self.scheduled_tickets
                .get(&key)
                .map(|existing| *existing == evidence),
        );
        let resolved = self.is_resolved(ticket.action, ticket.step);
        let verdict = action_record_kernel::schedule(resolved, held);
        if verdict == Verdict::Apply {
            self.scheduled_tickets.insert(key, evidence);
        }
        effect(verdict, ticket, "divergent action schedule ticket")
    }

    pub(crate) fn mark_completed_envelope_effect(
        &mut self,
        ticket: ActionTicket,
        output: SlotIdx,
        encoded_len: u32,
        taint: Taint,
        value_digest: [u8; 32],
        action_abi_digest: WorkflowDigest,
    ) -> RecoveryResult<ActionReplayEffect> {
        let key = (ticket.action, ticket.step);
        let evidence = ActionCompletionEvidence {
            ticket,
            output,
            encoded_len,
            taint,
            value_digest,
            action_abi_digest,
        };
        let schedule =
            action_record_kernel::compare(self.scheduled_tickets.get(&key).map(|held| {
                held.ticket == ticket
                    && held.output == output
                    && held.action_abi_digest == action_abi_digest
            }));
        let completion = action_record_kernel::compare(
            self.completed_envelopes
                .get(&key)
                .map(|existing| *existing == evidence),
        );
        let resolved = self.is_resolved(ticket.action, ticket.step);
        let verdict = action_record_kernel::complete(schedule, completion, resolved);
        if verdict == Verdict::Apply {
            self.completed_envelopes.insert(key, evidence);
            self.completed.insert(key);
        }
        effect(verdict, ticket, "divergent action completion envelope")
    }

}
}

#[path = "crates/vb_storage/src/recovery/types/replay.rs"]
mod replay {
fn effect(
    verdict: Verdict,
    ticket: ActionTicket,
    divergence: &str,
) -> RecoveryResult<ActionReplayEffect> {
    let detail = match verdict {
        Verdict::Apply => return Ok(ActionReplayEffect::Apply),
        Verdict::Duplicate => return Ok(ActionReplayEffect::Duplicate),
        Verdict::Blocked => {
            return Err(RecoveryError::NonIdempotentActionBlocked {
                action: ticket.action,
                step: ticket.step,
            });
        }
        Verdict::WrongSchedule => "action completion envelope does not match schedule ticket",
        Verdict::Diverged => divergence,
    };
    Err(RecoveryError::ReplayDivergence {
        step: ticket.step,
        detail: String::from(detail),
    })
}

}

#[path = "crates/vb_storage/src/recovery/retry_authority.rs"]
mod retry_authority {
impl ActionReplayTracker {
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

}
}
