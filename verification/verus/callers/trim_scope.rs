const CALLS: [&str; 2] = ["trim_scope::owns_key", "trim_scope::count_event"];

#[path = "crates/vb_storage/src/snapshots.rs"]
mod snapshots {
pub(crate) fn decode_snapshot_seq(key: &[u8], run: RunId) -> TrimResult<EventSeq> {
    match crate::keys::decode_storage_key(key) {
        Ok(StorageKey::RunSnapshot { run: key_run, seq })
            if crate::keys::trim_scope::owns_key(key_run.get(), run.get()) =>
        {
            Ok(seq)
        }
        _ => Err(TrimError::IncompleteTrim { deleted_count: 0 }),
    }
}
}

#[path = "crates/vb_storage/src/trimming/logic.rs"]
mod logic {
impl FjallJournal {
    fn count_pre_snapshot_events(
        &self,
        view: &fjall::Snapshot,
        run: RunId,
        cutoff: EventSeq,
    ) -> TrimResult<u64> {
        let prefix = crate::keys::run_prefix_key(run)?;
        view.prefix(&self.events, prefix)
            .try_fold(0u64, |count, row| {
                let key = row.key()?;
                let seq = decode_event_seq_for_trim(key.as_ref(), run, count)?;
                Ok(crate::keys::trim_scope::count_event(
                    count,
                    seq.get(),
                    cutoff.get(),
                ))
            })
    }
}
pub(crate) fn decode_event_seq_for_trim(
    key: &[u8],
    run: RunId,
    deleted_count: u64,
) -> TrimResult<EventSeq> {
    match decode_storage_key(key) {
        Ok(StorageKey::RunEvent { run: key_run, seq })
            if crate::keys::trim_scope::owns_key(key_run.get(), run.get()) =>
        {
            Ok(seq)
        }
        _ => Err(TrimError::IncompleteTrim { deleted_count }),
    }
}
}
