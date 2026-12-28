mod batch_shape;
mod selection;

use self::selection::{Selection, select_group};
use std::num::NonZeroUsize;

use crate::{
    error::JournalError,
    events::JournalEvent,
    types::{DurabilityProfile, JournalWriterQueueProfileCounts},
};

use super::{JournalWriterQueue, JournalWriterQueueState, QueuedJournalEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum QueuedJournalGroup {
    Single,
    AtomicBatchStart { event_count: NonZeroUsize },
    AtomicBatchMember,
}

impl JournalWriterQueue {
    pub(super) fn enqueue_batch(
        &self,
        events: Vec<JournalEvent>,
        profile: DurabilityProfile,
    ) -> Result<(), JournalError> {
        self.enqueue_batch_with_inputs(events, None, profile)
    }

    pub(super) fn enqueue_admission_batch(
        &self,
        events: Vec<JournalEvent>,
        inputs: crate::inputs::RunInputsRecord,
        profile: DurabilityProfile,
    ) -> Result<(), JournalError> {
        self.enqueue_batch_with_inputs(events, Some(inputs), profile)
    }

    fn enqueue_batch_with_inputs(
        &self,
        events: Vec<JournalEvent>,
        retained_inputs: Option<crate::inputs::RunInputsRecord>,
        profile: DurabilityProfile,
    ) -> Result<(), JournalError> {
        let Some(event_count) = validated_batch_count(&events, retained_inputs.as_ref())? else {
            return Ok(());
        };
        let mut state = self
            .state
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        if state.shutdown {
            return Err(JournalError::QueueShutdown);
        }
        let reservation =
            self.reserve_batch(&state, &events, retained_inputs.as_ref(), event_count)?;
        stage_batch(&mut state, events, retained_inputs, profile, reservation);
        Ok(())
    }

    fn reserve_batch(
        &self,
        state: &JournalWriterQueueState,
        events: &[JournalEvent],
        inputs: Option<&crate::inputs::RunInputsRecord>,
        event_count: NonZeroUsize,
    ) -> Result<BatchReservation, JournalError> {
        let input_bytes = inputs
            .map(retained_input_record_bytes)
            .transpose()?
            .unwrap_or(0);
        let record_bytes = self.checked_batch_bytes(state, events, input_bytes, event_count)?;
        let record_sizes = self.admission_record_sizes(events, input_bytes)?;
        let pending_bytes = super::reserve_pending_bytes(
            state.pending_bytes,
            record_bytes,
            self.max_pending_bytes,
        )?;
        Ok(BatchReservation {
            event_count,
            record_sizes,
            pending_bytes,
        })
    }

    fn admission_record_sizes(
        &self,
        events: &[JournalEvent],
        input_bytes: u64,
    ) -> Result<Vec<u64>, JournalError> {
        let mut sizes = batch_record_sizes(events, self.max_event_payload_bytes)?;
        if let Some(first) = sizes.first_mut() {
            *first = first
                .checked_add(input_bytes)
                .ok_or(JournalError::QueueCapacity)?;
        }
        Ok(sizes)
    }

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

struct BatchReservation {
    event_count: NonZeroUsize,
    record_sizes: Vec<u64>,
    pending_bytes: u64,
}

fn validated_batch_count(
    events: &[JournalEvent],
    inputs: Option<&crate::inputs::RunInputsRecord>,
) -> Result<Option<NonZeroUsize>, JournalError> {
    use batch_shape::Admission;
    match batch_shape::admission(events.is_empty(), inputs.is_some()) {
        Admission::Invalid => return Err(JournalError::InvalidEvent),
        Admission::Empty => return Ok(None),
        Admission::Validate => {
            let inputs = inputs.ok_or(JournalError::InvalidEvent)?;
            crate::inputs::validate_admission_inputs(events, inputs)?;
        }
        Admission::Plain => {}
    }
    let event_count = NonZeroUsize::new(events.len()).ok_or(JournalError::QueueCapacity)?;
    Ok(Some(event_count))
}

fn stage_batch(
    state: &mut JournalWriterQueueState,
    events: Vec<JournalEvent>,
    mut retained_inputs: Option<crate::inputs::RunInputsRecord>,
    profile: DurabilityProfile,
    reservation: BatchReservation,
) {
    for ((position, event), record_bytes) in
        events.into_iter().enumerate().zip(reservation.record_sizes)
    {
        state.pending.push_back(QueuedJournalEvent {
            event,
            retained_inputs: if batch_shape::batch_head(position) {
                retained_inputs.take()
            } else {
                None
            },
            record_bytes,
            profile,
            group: group_for_batch_position(position, reservation.event_count),
        });
    }
    state.pending_bytes = reservation.pending_bytes;
}

pub(super) fn selected_flush_len(
    state: &JournalWriterQueueState,
    batch_size: usize,
) -> Result<usize, JournalError> {
    let mut selected = 0usize;
    while selected < batch_size {
        let Some(item) = state.pending.get(selected) else {
            break;
        };
        let span = queued_event_span(item)?;
        match select_group(selected, span, state.pending.len(), batch_size) {
            Selection::Overflow => return Err(JournalError::QueueCapacity),
            Selection::Invalid => return Err(JournalError::WriteLockPoisoned),
            Selection::Stop => break,
            Selection::Advance(candidate) => selected = candidate,
        }
    }
    Ok(selected)
}

pub(super) fn count_profile(
    counts: &mut JournalWriterQueueProfileCounts,
    profile: DurabilityProfile,
) {
    match profile {
        DurabilityProfile::Journaled => {
            counts.journaled = counts.journaled.saturating_add(1);
        }
        DurabilityProfile::Strict => {
            counts.strict = counts.strict.saturating_add(1);
        }
        DurabilityProfile::Volatile => {}
    }
}

fn batch_record_sizes(
    events: &[JournalEvent],
    max_payload_bytes: u32,
) -> Result<Vec<u64>, JournalError> {
    events
        .iter()
        .map(|event| super::check_event_payload_size(event, max_payload_bytes))
        .collect()
}

fn total_batch_record_bytes(
    events: &[JournalEvent],
    max_payload_bytes: u32,
) -> Result<Option<u64>, JournalError> {
    events.iter().try_fold(Some(0_u64), |total, event| {
        let record_bytes = super::check_event_payload_size(event, max_payload_bytes)?;
        Ok(super::pending_room::charge_batch(total, record_bytes))
    })
}

fn retained_input_record_bytes(
    inputs: &crate::inputs::RunInputsRecord,
) -> Result<u64, JournalError> {
    let payload_bytes = postcard::experimental::serialized_size(inputs)
        .map_err(JournalError::PostcardEncodeFailed)?;
    let payload_len = u32::try_from(payload_bytes).map_err(|_| JournalError::PayloadTooLarge {
        len: u32::MAX,
        max: crate::constants::MAX_RUN_INPUT_BYTES,
    })?;
    if payload_len > crate::constants::MAX_RUN_INPUT_BYTES {
        return Err(JournalError::PayloadTooLarge {
            len: payload_len,
            max: crate::constants::MAX_RUN_INPUT_BYTES,
        });
    }
    u64::from(payload_len)
        .checked_add(u64::from(crate::constants::RECORD_HEADER_LEN))
        .ok_or(JournalError::QueueCapacity)
}

fn group_for_batch_position(position: usize, event_count: NonZeroUsize) -> QueuedJournalGroup {
    use batch_shape::Group;
    match batch_shape::group_at(position, event_count.get()) {
        Group::Single => QueuedJournalGroup::Single,
        Group::Start => QueuedJournalGroup::AtomicBatchStart { event_count },
        Group::Member => QueuedJournalGroup::AtomicBatchMember,
    }
}

fn queued_event_span(item: &QueuedJournalEvent) -> Result<usize, JournalError> {
    match item.group {
        QueuedJournalGroup::Single => Ok(1),
        QueuedJournalGroup::AtomicBatchStart { event_count } => Ok(event_count.get()),
        QueuedJournalGroup::AtomicBatchMember => Err(JournalError::WriteLockPoisoned),
    }
}

#[test]
fn batch_charge_matches_stored_bytes() -> Result<(), Box<dyn std::error::Error>> {
    use crate::constants::{MAX_JOURNAL_EVENT_PAYLOAD_BYTES, RECORD_HEADER_BYTES};
    use vb_core::{RunId, WorkflowDigest};
    let digest = WorkflowDigest::from_bytes([4; 32]);
    let mut events = Vec::new();
    let mut expected = 0u64;
    for index in 1..=256 {
        let run = RunId::new(index);
        let event = JournalEvent::RunAccepted {
            run,
            seq: crate::EventSeq::new(index),
            workflow: digest,
        };
        let len = postcard::to_allocvec(&event)?.len();
        if total_batch_record_bytes(std::slice::from_ref(&event), u32::try_from(len - 1)?).is_ok() {
            return Err("event cap".into());
        }
        expected += u64::try_from(RECORD_HEADER_BYTES + len)?;
        events.push(event);
        if total_batch_record_bytes(&events, MAX_JOURNAL_EVENT_PAYLOAD_BYTES)? != Some(expected) {
            return Err("batch charge".into());
        }
        let slots = vec![(
            vb_core::SlotIdx::new(0),
            vb_core::SlotValue::I64(i64::try_from(index)?),
        )];
        let input = crate::inputs::compute_input_digest(&slots)?;
        let bytes = postcard::to_allocvec(&(run, digest, digest, digest, input, slots))?;
        let record: crate::inputs::RunInputsRecord = postcard::from_bytes(&bytes)?;
        if retained_input_record_bytes(&record)?
            != u64::try_from(RECORD_HEADER_BYTES + bytes.len())?
        {
            return Err("retained input charge".into());
        }
    }
    Ok(())
}
