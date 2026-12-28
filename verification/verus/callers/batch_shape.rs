const CALLS: [&str; 3] = ["batch_shape::admission", "batch_shape::batch_head", "batch_shape::group_at"];

#[path = "crates/vb_storage/src/queue/writer/group.rs"]
mod group {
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
fn group_for_batch_position(position: usize, event_count: NonZeroUsize) -> QueuedJournalGroup {
    use batch_shape::Group;
    match batch_shape::group_at(position, event_count.get()) {
        Group::Single => QueuedJournalGroup::Single,
        Group::Start => QueuedJournalGroup::AtomicBatchStart { event_count },
        Group::Member => QueuedJournalGroup::AtomicBatchMember,
    }
}
}
