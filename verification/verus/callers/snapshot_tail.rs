const CALLS: [&str; 1] = ["tail_kernel::tail_row"];

#[path = "crates/vb_storage/src/recovery/hydrate/validate.rs"]
mod validate {
pub(crate) fn validate_snapshot_recovery_inputs(
    snapshot: &RunSnapshot,
    tail_events: &[JournalEvent],
    run_id: RunId,
) -> RecoveryResult<()> {
    validate_snapshot_metadata(snapshot.run, snapshot.seq, run_id)
        .map_err(snapshot_input_violation_to_error)?;
    validate_tail_events_match_run(tail_events, run_id)?;
    validate_tail_events_after_snapshot(tail_events, snapshot)?;
    validate_recovery_data_present(
        tail_events.is_empty(),
        snapshot.slots.is_empty(),
        snapshot.taint.is_empty(),
        run_id,
    )
    .map_err(snapshot_input_violation_to_error)
}

fn validate_tail_events_after_snapshot(
    tail_events: &[JournalEvent],
    snapshot: &RunSnapshot,
) -> RecoveryResult<()> {
    let mut prev_seq = snapshot.seq;
    for event in tail_events {
        validate_tail_seq_after_snapshot(TailEventMetadata::from_event(event), snapshot.seq)
            .map_err(snapshot_input_violation_to_error)?;
        let actual_seq = event.seq();
        match tail_row(snapshot.seq.get(), prev_seq.get(), actual_seq.get()) {
            TailRow::Next => prev_seq = actual_seq,
            TailRow::Covered | TailRow::Gap => {
                return Err(snapshot_input_violation_to_error(
                    SnapshotRecoveryInputViolation::TailSeqGap {
                        snapshot_seq: prev_seq,
                        actual_seq,
                    },
                ));
            }
        }
    }
    Ok(())
}

}
