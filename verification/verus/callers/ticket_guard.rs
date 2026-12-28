const CALLS: [&str; 4] = ["ticket_guard::in_capacity", "ticket_guard::successor", "ticket_guard::timely", "ticket_guard::attested"];
#[path = "crates/vb_storage/src/executor/authority.rs"]
mod authority {
impl RegisterGrant {
    pub(super) fn validate(&self, ticket: ActionTicket) -> Result<(), ExecutorError> {
        if self.ticket != ticket {
            return Err(ExecutorError::Unauthorized);
        }
        if !vb_core::action::action_ticket_has_valid_key(ticket)
            || !crate::ticket_guard::in_capacity(
                ticket.run_attempt,
                ticket.attempt,
                ticket.capacity,
            )
        {
            return Err(ExecutorError::InvalidTicket);
        }
        Ok(())
    }
}
}
#[path = "crates/vb_storage/src/retry_timer.rs"]
mod retry_timer {
impl RetryTimerV1 {
    pub fn validate(&self) -> Result<(), crate::JournalError> {
        let ticket = self.failed_ticket;
        use crate::ticket_guard;
        let size = !self.checkpoint.is_empty()
            && u32::try_from(self.checkpoint.len())
                .is_ok_and(|len| len <= crate::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES);
        let version = self.version == 1;
        let generation = self.generation != 0;
        let owner = ticket.run.get() != 0;
        let attempts =
            ticket_guard::in_capacity(ticket.run_attempt, ticket.attempt, ticket.capacity)
                && ticket_guard::successor(
                    ticket.attempt,
                    self.next_attempt,
                    ticket.capacity,
                    vb_core::limits::MAX_RETRY_ATTEMPTS,
                );
        let delay = ticket_guard::timely(
            self.scheduled_unix_ms,
            self.deadline_unix_ms,
            vb_core::workflow::CompiledRetryPolicy::MAX_DELAY_MS,
        );
        let key = version
            && generation
            && owner
            && attempts
            && delay
            && size
            && vb_core::action::action_ticket_has_valid_key(ticket);
        if !ticket_guard::attested(
            version,
            generation,
            owner,
            size,
            key,
            key && blake3::hash(&self.checkpoint).as_bytes() == &self.checkpoint_digest,
        ) {
            return Err(crate::JournalError::InvalidEvent);
        }
        Ok(())
    }
}
}
