const CALLS: [&str; 1] = ["history_room::may_serve"];

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_006.rs"]
mod chunk_006 {
impl Shard {
    pub(in crate::shard) fn history_has_room(&self, run: RunId) -> bool {
        if self.journal.storage_journal().is_none() {
            return true;
        }
        let evidence = EvidenceCollector::new().capacity();
        let batch = self.journal.batch_capacity().unwrap_or(evidence).min(evidence);
        let held = self.journal_sequence_for(run).get();
        u64::try_from(batch).is_ok_and(|batch| {
            history_room::may_serve(
                held,
                batch.saturating_add(history_room::ROWS_AROUND_A_DRIVE),
                history_room::ENDING_ROWS,
                vb_storage::MAX_RUN_EVENTS,
            )
        })
    }

}
}

#[path = "crates/vb_runtime/src/shard/mod.rs"]
mod shard {
#[must_use]
pub const fn history_fits_drive(held: u64, batch: u64) -> bool {
    history_room::may_serve(
        held,
        batch.saturating_add(history_room::ROWS_AROUND_A_DRIVE),
        history_room::ENDING_ROWS,
        vb_storage::MAX_RUN_EVENTS,
    )
}
}
