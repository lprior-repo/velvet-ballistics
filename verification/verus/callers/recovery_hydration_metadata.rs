const CALLS: [&str; 3] = ["metadata_rules::same_run", "metadata_rules::after_snapshot", "metadata_rules::has_evidence"];

#[path = "crates/vb_storage/src/recovery/hydrate/preconditions.rs"]
mod preconditions {
pub(crate) const fn validate_snapshot_metadata(
    snapshot_run: RunId,
    snapshot_seq: crate::EventSeq,
    run_id: RunId,
) -> Result<(), SnapshotRecoveryInputViolation> {
    if metadata_rules::same_run(snapshot_run.get(), run_id.get()) {
        Ok(())
    } else {
        Err(SnapshotRecoveryInputViolation::SnapshotRunMismatch {
            expected_run: run_id,
            snapshot_run,
            snapshot_seq,
        })
    }
}

pub(crate) const fn validate_tail_run_metadata(
    event: TailEventMetadata,
    run_id: RunId,
) -> Result<(), SnapshotRecoveryInputViolation> {
    if metadata_rules::same_run(event.run.get(), run_id.get()) {
        Ok(())
    } else {
        Err(SnapshotRecoveryInputViolation::TailRunMismatch {
            expected: run_id,
            actual: event.run,
        })
    }
}

pub(crate) const fn validate_tail_seq_after_snapshot(
    event: TailEventMetadata,
    snapshot_seq: crate::EventSeq,
) -> Result<(), SnapshotRecoveryInputViolation> {
    if metadata_rules::after_snapshot(event.seq.get(), snapshot_seq.get()) {
        Ok(())
    } else {
        Err(SnapshotRecoveryInputViolation::TailSeqNotAfterSnapshot {
            snapshot_seq,
            actual_seq: event.seq,
        })
    }
}

pub(crate) const fn validate_recovery_data_present(
    tail_events_empty: bool,
    snapshot_slots_empty: bool,
    snapshot_taint_empty: bool,
    run_id: RunId,
) -> Result<(), SnapshotRecoveryInputViolation> {
    if !metadata_rules::has_evidence(
        tail_events_empty,
        snapshot_slots_empty,
        snapshot_taint_empty,
    ) {
        Err(SnapshotRecoveryInputViolation::NoRecoveryData { run: run_id })
    } else {
        Ok(())
    }
}

}
