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
    // Postcard encodes the newtype variant as a u32 tag followed by the
    // tuple in wire_serialize_wait_ask. The Vec contributes its varint length
    // and exactly one byte per element. Do not include the record header.
    fn fits_event(
        &self,
        run: vb_core::RunId,
        seq: crate::EventSeq,
        step: vb_core::StepIdx,
        attempt: u16,
    ) -> bool {
        let Self {
            version,
            failed_ticket,
            next_attempt,
            generation,
            scheduled_unix_ms,
            deadline_unix_ms,
            checkpoint_digest,
            checkpoint,
        } = self;
        let tag = u32::from(crate::RecordKind::RetryTimerScheduled.id());
        let prefix = (
            tag,
            run,
            seq,
            step,
            attempt,
            version,
            failed_ticket,
            next_attempt,
            generation,
            scheduled_unix_ms,
            deadline_unix_ms,
            checkpoint_digest,
            checkpoint.len(),
        );
        postcard::experimental::serialized_size(&prefix)
            .ok()
            .and_then(|bytes| bytes.checked_add(checkpoint.len()))
            .and_then(|bytes| u32::try_from(bytes).ok())
            .is_some_and(|bytes| bytes <= crate::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES)
    }

    /// Validate the actual row, including its variable-width journal sequence.
    pub fn validate_for_event(
        &self,
        run: vb_core::RunId,
        seq: crate::EventSeq,
        step: vb_core::StepIdx,
        attempt: u16,
    ) -> Result<(), crate::JournalError> {
        if !self.fits_event(run, seq, step, attempt) {
            return Err(crate::JournalError::InvalidEvent);
        }
        self.validate()
    }

    pub fn validate(&self) -> Result<(), crate::JournalError> {
        let ticket = self.failed_ticket;
        use crate::ticket_guard;
        let size = !self.checkpoint.is_empty()
            && self.fits_event(
                ticket.run,
                crate::EventSeq::ZERO,
                ticket.step,
                ticket.run_attempt,
            );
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
#[path = "crates/vb_runtime/src/journal/chunk_002b.rs"]
mod endpoint_retry_timer_event {
fn retry_timer_event(
    event: RuntimeJournalEvent,
    seq: EventSeq,
) -> RuntimeResult<Option<JournalEvent>> {
    match event {
        RuntimeJournalEvent::RetryTimerScheduled { run, step, timer } => {
            let attempt = timer.failed_ticket.run_attempt;
            timer.validate_for_event(run, seq, step, attempt)?;
            Ok(Some(JournalEvent::RetryTimerScheduled {
                run,
                seq,
                step,
                attempt,
                timer,
            }))
        }
        _ => Ok(None),
    }
}
}
