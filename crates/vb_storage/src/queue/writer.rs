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
mod shutdown;
mod stage;

use self::group::{QueuedJournalGroup, count_profile};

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

/// Bounded in-memory queue for journal writer batching.
#[derive(Debug)]
pub struct JournalWriterQueue {
    state: Mutex<JournalWriterQueueState>,
    capacity: usize,
    batch_size: usize,
    max_event_payload_bytes: u32,
    max_pending_bytes: u64,
}

impl JournalWriterQueue {
    /// Creates a bounded writer queue.
    pub fn new(
        capacity: usize,
        batch_size: usize,
        limits: StorageLimits,
    ) -> Result<Self, JournalError> {
        let capacity = JournalQueueCapacity::try_from_usize(capacity)?;
        let batch_size = JournalBatchSize::try_from_usize(batch_size)?;
        Self::with_contracts(capacity, batch_size, limits)
    }

    /// Creates a bounded writer queue from validated domain contracts.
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
        // Atomic groups may exceed `batch_size`, but never total queue capacity.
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
        })
    }

    /// Enqueues an event for journaled append.
    pub fn enqueue_journaled(&self, event: JournalEvent) -> Result<(), JournalError> {
        self.enqueue(event, DurabilityProfile::Journaled)
    }

    /// Enqueues a same-run batch for journaled append without permitting a later flush to split it.
    pub fn enqueue_journaled_batch(&self, events: Vec<JournalEvent>) -> Result<(), JournalError> {
        self.enqueue_batch(events, DurabilityProfile::Journaled)
    }

    /// Enqueues admission events and their retained inputs as one bounded group.
    pub fn enqueue_journaled_admission_batch(
        &self,
        events: Vec<JournalEvent>,
        inputs: RunInputsRecord,
    ) -> Result<(), JournalError> {
        self.enqueue_admission_batch(events, inputs, DurabilityProfile::Journaled)
    }

    /// Enqueues an event for strict append.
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
        // Fail fast on oversized payloads before capacity: payload size is an
        // intrinsic, permanent property of the event, while queue occupancy is
        // transient. Accepting an oversized event would poison every later
        // flush, because failed staging leaves the batch owned by the queue
        // and healthy entries behind the poison never drain.
        let record_bytes = check_event_payload_size(&event, self.max_event_payload_bytes)?;
        if state.pending.len() >= self.capacity {
            return Err(JournalError::QueueFull);
        }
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

    /// Returns the highest per-run sequence still waiting in the queue, or
    /// `None` when no queued event belongs to `run`. The scan is bounded by
    /// the queue capacity. Callers derive the durable watermark as
    /// "everything below the emitted watermark that is not pending".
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

    /// Returns pending write counts split by durability profile.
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

    /// Probes whether the queue can currently accept another journaled write.
    ///
    /// This does not enqueue a sentinel event or mutate queue state.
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

    /// Flushes queued journal writes until the queue is empty.
    ///
    /// Maximum iterations: capacity + 1. Atomic queued batches are never split,
    /// so one flush can deliberately drain fewer than `batch_size` events when
    /// the next queued item is an indivisible batch. The queue capacity is still
    /// a static bound, and every non-empty flush drains at least one event.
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

    /// Closes the queue to new writes and drains all accepted writes durably.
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

/// Rejects events whose postcard payload exceeds the flush-time staging
/// limit, before they can enter the queue and poison later flushes.
///
/// Measures with [`postcard::experimental::serialized_size`] (allocation-free walk)
/// and applies the same [`crate::codec::payload::payload_len_u32`] bound
/// that [`encode_record`](crate::codec::encode_record) enforces at staging,
/// so the gate agrees exactly with flush-time behavior and adds no encode
/// pass: the event is still encoded once, at staging.
pub(super) fn check_event_payload_size(
    event: &JournalEvent,
    max_payload_bytes: u32,
) -> Result<u64, JournalError> {
    if event.run_id().get() == 0 {
        return Err(JournalError::InvalidRunId {
            run: event.run_id(),
        });
    }
    let size = postcard::experimental::serialized_size(event).map_err(JournalError::Encode)?;
    crate::codec::payload::payload_len_u32(size, max_payload_bytes)?;
    u64::try_from(size)
        .map_err(|_| JournalError::SequenceOverflow)?
        .checked_add(u64::from(crate::constants::RECORD_HEADER_LEN))
        .ok_or(JournalError::SequenceOverflow)
}

pub(super) fn reserve_pending_bytes(
    pending_bytes: u64,
    record_bytes: u64,
    max_pending_bytes: u64,
) -> Result<u64, JournalError> {
    let attempted =
        pending_bytes
            .checked_add(record_bytes)
            .ok_or(JournalError::JournalBatchBytesExceeded {
                attempted: u64::MAX,
                limit: max_pending_bytes,
            })?;
    if attempted > max_pending_bytes {
        return Err(JournalError::JournalBatchBytesExceeded {
            attempted,
            limit: max_pending_bytes,
        });
    }
    Ok(attempted)
}

#[cfg(test)]
mod flush_tests;
#[cfg(test)]
mod queue_bytes_tests;
#[cfg(test)]
mod queue_failure_tests;
