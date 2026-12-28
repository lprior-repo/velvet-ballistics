const CALLS: [&str; 2] = ["append_place::continues", "append_place::has_room"];

#[path = "crates/vb_storage/src/journal/append.rs"]
mod append {
impl FjallJournal {
    pub(crate) fn check_append_place(
        &self,
        run: RunId,
        seq: EventSeq,
        previous_staged: bool,
    ) -> Result<(), JournalError> {
        let held = previous_staged || self.holds_row_before(run, seq)?;
        let snapshot = if held {
            None
        } else {
            self.latest_snapshot_seq(run)?
        };
        if !append_place::continues(seq.get(), held, snapshot) {
            return Err(JournalError::SequenceGap {
                expected: self.next_free_seq(run, snapshot)?,
                actual: seq,
            });
        }
        self.check_append_room(run, seq)
    }

    fn check_append_room(&self, run: RunId, seq: EventSeq) -> Result<(), JournalError> {
        if append_place::has_room(seq.get(), 0, MAX_RUN_EVENTS) {
            return Ok(());
        }
        let view = self.database.snapshot();
        let first_kept = match view.prefix(&self.events, run_prefix_key(run)?).next() {
            Some(row) => decode_run_event_key(row.key()?.as_ref(), run)?.1.get(),
            None => seq.get(),
        };
        if append_place::has_room(seq.get(), first_kept, MAX_RUN_EVENTS) {
            return Ok(());
        }
        let limit = usize::try_from(MAX_RUN_EVENTS).map_err(|_| JournalError::SequenceOverflow)?;
        Err(JournalError::TooManyEvents {
            run,
            limit,
            observed: limit.saturating_add(1),
        })
    }

}
}
