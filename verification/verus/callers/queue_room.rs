const CALLS: [&str; 4] = ["pending_room::charge_batch", "pending_room::hold", "pending_room::retire", "pending_room::places"];

#[path = "crates/vb_storage/src/queue/writer.rs"]
mod writer {
pub(super) fn reserve_pending_bytes(
    pending_bytes: u64,
    record_bytes: u64,
    max_pending_bytes: u64,
) -> Result<u64, JournalError> {
    match pending_room::hold(pending_bytes, record_bytes, max_pending_bytes) {
        Room::Fits(total) => Ok(total),
        Room::TooMany(attempted) => Err(JournalError::JournalBatchBytesExceeded {
            attempted,
            limit: max_pending_bytes,
        }),
    }
}

pub(super) fn require_places(
    held: usize,
    wanted: usize,
    capacity: usize,
) -> Result<(), JournalError> {
    match pending_room::places(held, wanted, capacity) {
        Places::Free => Ok(()),
        Places::Full => Err(JournalError::QueueFull),
        Places::Broken => Err(JournalError::QueueCapacity),
    }
}

}

#[path = "crates/vb_storage/src/queue/writer/flush.rs"]
mod flush {
fn pending_bytes_after_retirement(
    state: &JournalWriterQueueState,
    written: usize,
) -> Result<u64, JournalError> {
    if state.pending.len() < written {
        return Err(JournalError::WriteLockPoisoned);
    }
    let retired_bytes = state
        .pending
        .iter()
        .take(written)
        .try_fold(0_u64, |total, item| {
            total
                .checked_add(item.record_bytes)
                .ok_or(JournalError::WriteLockPoisoned)
        })?;
    super::pending_room::retire(state.pending_bytes, retired_bytes)
        .ok_or(JournalError::WriteLockPoisoned)
}

}

#[path = "crates/vb_storage/src/queue/writer/group.rs"]
mod group {
impl JournalWriterQueue {
    fn checked_batch_bytes(
        &self,
        state: &JournalWriterQueueState,
        events: &[JournalEvent],
        input_bytes: u64,
        event_count: NonZeroUsize,
    ) -> Result<u64, JournalError> {
        let records = total_batch_record_bytes(events, self.max_event_payload_bytes)?;
        let record_bytes = super::pending_room::charge_batch(records, input_bytes);
        super::require_places(state.pending.len(), event_count.get(), self.capacity)?;
        record_bytes.ok_or(JournalError::JournalBatchBytesExceeded {
            attempted: u64::MAX,
            limit: self.max_pending_bytes,
        })
    }

}
}

#[path = "crates/vb_storage/src/queue/writer.rs"]
mod writer {
impl JournalWriterQueue {
    fn enqueue(&self, event: JournalEvent, profile: DurabilityProfile) -> Result<(), JournalError> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        if state.shutdown {
            return Err(JournalError::QueueShutdown);
        }
        let record_bytes = check_event_payload_size(&event, self.max_event_payload_bytes)?;
        require_places(state.pending.len(), 1, self.capacity)?;
        let pending_bytes =
            reserve_pending_bytes(state.pending_bytes, record_bytes, self.max_pending_bytes)?;
        state.pending_bytes = pending_bytes;
        state.pending.push_back(QueuedJournalEvent {
            event,
            retained_inputs: None,
            record_bytes,
            profile,
            group: QueuedJournalGroup::Single,
        });
        Ok(())
    }

}
}

#[path = "crates/vb_storage/src/queue/writer/group.rs"]
mod batch {
fn total_batch_record_bytes(
    events: &[JournalEvent],
    max_payload_bytes: u32,
) -> Result<Option<u64>, JournalError> {
    events.iter().try_fold(Some(0_u64), |total, event| {
        let record_bytes = super::check_event_payload_size(event, max_payload_bytes)?;
        Ok(super::pending_room::charge_batch(total, record_bytes))
    })
}
}
