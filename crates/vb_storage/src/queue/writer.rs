use std::collections::VecDeque;
use std::sync::Mutex;

use crate::{
    error::JournalError,
    events::JournalEvent,
    inputs::RunInputsRecord,
    journal::FjallJournal,
    types::{
        DurabilityProfile, JournalBatchSize, JournalQueueCapacity, JournalWriterFlushReport,
        JournalWriterQueueProfileCounts, StorageLimits,
    },
};

mod flush;
mod group;
mod pending_room;
mod shutdown;
mod stage;

use self::group::{QueuedJournalGroup, count_profile};
use self::pending_room::{Places, Room};

#[derive(Debug, Clone)]
struct QueuedJournalEvent {
    event: JournalEvent,
    retained_inputs: Option<RunInputsRecord>,
    record_bytes: u64,
    profile: DurabilityProfile,
    group: QueuedJournalGroup,
}

#[derive(Debug, Clone)]
struct JournalWriterQueueState {
    pending: VecDeque<QueuedJournalEvent>,
    pending_bytes: u64,
    shutdown: bool,
}

#[derive(Debug)]
pub struct JournalWriterQueue {
    state: Mutex<JournalWriterQueueState>,
    capacity: usize,
    batch_size: usize,
    max_event_payload_bytes: u32,
    max_pending_bytes: u64,
    max_record_bytes: u64,
}

impl JournalWriterQueue {
    pub fn new(
        capacity: usize,
        batch_size: usize,
        limits: StorageLimits,
    ) -> Result<Self, JournalError> {
        let capacity = JournalQueueCapacity::try_from_usize(capacity)?;
        let batch_size = JournalBatchSize::try_from_usize(batch_size)?;
        Self::with_contracts(capacity, batch_size, limits)
    }

    pub fn with_contracts(
        capacity: JournalQueueCapacity,
        batch_size: JournalBatchSize,
        limits: StorageLimits,
    ) -> Result<Self, JournalError> {
        let max_event_payload_bytes = limits
            .max_journal_event_payload_bytes
            .min(crate::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES);
        let max_record_bytes = u64::from(max_event_payload_bytes)
            .checked_add(u64::from(crate::constants::RECORD_HEADER_LEN))
            .ok_or(JournalError::QueueCapacity)?;
        let max_pending_bytes = u64::try_from(capacity.get())
            .map_err(|_| JournalError::QueueCapacity)?
            .checked_mul(max_record_bytes)
            .ok_or(JournalError::QueueCapacity)?;
        Ok(Self {
            state: Mutex::new(JournalWriterQueueState {
                pending: VecDeque::with_capacity(capacity.get()),
                pending_bytes: 0,
                shutdown: false,
            }),
            capacity: capacity.get(),
            batch_size: batch_size.get(),
            max_event_payload_bytes,
            max_pending_bytes,
            max_record_bytes,
        })
    }

    /// Number of events that a single batch append can add right now.
    ///
    /// The room is the smaller of the free event slots and the free pending
    /// bytes divided by the largest possible record. Every event that fits in
    /// that many records is accepted by `enqueue_batch`, so a batch of this
    /// size never fails with `QueueFull` from the count or byte limits.
    pub fn free_event_room(&self) -> Result<usize, JournalError> {
        let state = self
            .state
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        let free_slots = self.capacity.saturating_sub(state.pending.len());
        let free_bytes = self.max_pending_bytes.saturating_sub(state.pending_bytes);
        let byte_slots = free_bytes.checked_div(self.max_record_bytes).unwrap_or(0);
        Ok(usize::try_from(byte_slots).map_or(free_slots, |bytes| free_slots.min(bytes)))
    }

    /// Largest batch the queue can ever accept: the smaller of the slot count
    /// and the byte budget of an empty queue, each event at its largest record.
    #[must_use]
    pub fn event_capacity(&self) -> usize {
        let byte_slots = self
            .max_pending_bytes
            .checked_div(self.max_record_bytes)
            .unwrap_or(0);
        usize::try_from(byte_slots).map_or(self.capacity, |bytes| self.capacity.min(bytes))
    }

    pub fn enqueue_journaled(&self, event: JournalEvent) -> Result<(), JournalError> {
        self.enqueue(event, DurabilityProfile::Journaled)
    }

    pub fn enqueue_journaled_batch(&self, events: Vec<JournalEvent>) -> Result<(), JournalError> {
        self.enqueue_batch(events, DurabilityProfile::Journaled)
    }

    pub fn enqueue_journaled_admission_batch(
        &self,
        events: Vec<JournalEvent>,
        inputs: RunInputsRecord,
    ) -> Result<(), JournalError> {
        self.enqueue_admission_batch(events, inputs, DurabilityProfile::Journaled)
    }

    pub fn enqueue_strict(&self, event: JournalEvent) -> Result<(), JournalError> {
        self.enqueue(event, DurabilityProfile::Strict)
    }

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

    pub fn pending_high_water_for_run(
        &self,
        run: vb_core::RunId,
    ) -> Result<Option<crate::EventSeq>, JournalError> {
        let state = self
            .state
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        let mut high_water: Option<crate::EventSeq> = None;
        for item in &state.pending {
            if item.event.run_id() == run {
                let event_seq = item.event.seq();
                high_water = Some(high_water.map_or(event_seq, |current| current.max(event_seq)));
            }
        }
        Ok(high_water)
    }

    pub fn pending_profile_counts(&self) -> Result<JournalWriterQueueProfileCounts, JournalError> {
        let state = self
            .state
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        let mut counts = JournalWriterQueueProfileCounts {
            journaled: 0,
            strict: 0,
        };
        for item in &state.pending {
            count_profile(&mut counts, item.profile);
        }
        Ok(counts)
    }

    /// The rows that wait, oldest first.
    #[cfg(any(test, feature = "test-util"))]
    pub fn pending_events(&self) -> Result<Vec<JournalEvent>, JournalError> {
        let state = self
            .state
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        Ok(state
            .pending
            .iter()
            .map(|item| item.event.clone())
            .collect())
    }

    pub fn probe_accepting_writes(&self) -> Result<(), JournalError> {
        let state = self
            .state
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        if state.shutdown {
            return Err(JournalError::QueueShutdown);
        }
        if state.pending.len() >= self.capacity || state.pending_bytes >= self.max_pending_bytes {
            return Err(JournalError::QueueFull);
        }
        Ok(())
    }

    pub fn drain_all(
        &self,
        journal: &FjallJournal,
    ) -> Result<JournalWriterFlushReport, JournalError> {
        let mut total = JournalWriterFlushReport {
            drained: 0,
            written: 0,
        };

        let max_iterations = self.capacity.saturating_add(1);
        for _ in 0..max_iterations {
            let report = self.flush_batch(journal)?;
            if report.drained == 0 {
                return Ok(total);
            }
            total.drained = total.drained.saturating_add(report.drained);
            total.written = total.written.saturating_add(report.written);
        }
        Ok(total)
    }

    pub fn shutdown(
        &self,
        journal: &FjallJournal,
    ) -> Result<JournalWriterFlushReport, JournalError> {
        {
            let mut state = self
                .state
                .lock()
                .map_err(|_| JournalError::WriteLockPoisoned)?;
            state.shutdown = true;
        }
        self.drain_all(journal)
    }
}

pub(super) fn check_event_payload_size(
    event: &JournalEvent,
    max_payload_bytes: u32,
) -> Result<u64, JournalError> {
    if event.run_id().get() == 0 {
        return Err(JournalError::InvalidRunId {
            run: event.run_id(),
        });
    }
    if !event.has_valid_attempt() {
        return Err(JournalError::InvalidEvent);
    }
    let size = postcard::experimental::serialized_size(event).map_err(JournalError::Encode)?;
    crate::codec::payload::payload_len_u32(size, max_payload_bytes)?;
    u64::try_from(size)
        .map_err(|_| JournalError::SequenceOverflow)?
        .checked_add(u64::from(crate::constants::RECORD_HEADER_LEN))
        .ok_or(JournalError::SequenceOverflow)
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

#[cfg(test)]
mod flush_tests;
#[cfg(test)]
mod queue_bytes_tests;
#[cfg(test)]
mod queue_failure_tests;
#[cfg(test)]
mod queue_model_tests;

#[cfg(test)]
mod retry_journal_dst;

#[cfg(test)]
mod crash_dst;
