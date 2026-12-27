const CALLS: [&str; 2] = ["append_baseline::baseline", "append_baseline::may_append"];

#[path = "crates/vb_storage/src/journal/append.rs"]
mod append {
impl FjallJournal {
    pub(crate) fn check_append_baseline(
        &self,
        run: RunId,
        seq: EventSeq,
    ) -> Result<(), JournalError> {
        // Snapshots on complete histories are replay optimizations, not fences.
        // Sequence zero, once present, cannot be removed by the current writer.
        if self
            .events
            .contains_key(run_event_key(run, EventSeq::ZERO)?)?
        {
            return Ok(());
        }
        let view = self.database.snapshot();
        let Some(snapshot_row) = self.latest_snapshot_row(&view, run) else {
            return Ok(());
        };
        let snapshot_seq = decode_snapshot_seq(snapshot_row.key()?.as_ref(), run)?;
        let first_kept = match view.prefix(&self.events, run_prefix_key(run)?).next() {
            Some(row) => Some(decode_run_event_key(row.key()?.as_ref(), run)?.1.get()),
            None => None,
        };
        let baseline = append_baseline::baseline(snapshot_seq.get(), first_kept);
        if !append_baseline::may_append(seq.get(), baseline) {
            return Err(JournalError::AppendBeforeRetainedBaseline {
                run,
                seq,
                baseline: EventSeq::new(baseline),
            });
        }
        Ok(())
    }

}
}
