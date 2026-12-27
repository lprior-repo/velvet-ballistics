const CALLS: [&str; 2] = ["sequence::judge", "sequence::successor"];

#[path = "crates/vb_storage/src/codec/mod.rs"]
mod root {
pub(crate) fn next_seq(seq: EventSeq) -> Result<EventSeq, JournalError> {
    sequence::successor(seq.get())
        .map(EventSeq::new)
        .ok_or(JournalError::SequenceOverflow)
}

pub(crate) fn validate_replayed_event(
    run: vb_core::RunId,
    expected: EventSeq,
    event: &JournalEvent,
) -> Result<(), JournalError> {
    match sequence::judge(event.run_id() == run, expected.get(), event.seq().get()) {
        sequence::RowOrder::InOrder => Ok(()),
        sequence::RowOrder::WrongRun => Err(JournalError::WrongRun {
            expected: run,
            actual: event.run_id(),
        }),
        sequence::RowOrder::Gap => Err(JournalError::SequenceGap {
            expected,
            actual: event.seq(),
        }),
    }
}

}

#[path = "crates/vb_storage/src/journal/replay.rs"]
mod replay {
fn validate_replay_sequence(
    run: vb_core::RunId,
    expected: &mut Option<EventSeq>,
    event: &JournalEvent,
) -> Result<(), JournalError> {
    let expected_seq = match *expected {
        Some(seq) => seq,
        None => event.seq(),
    };
    crate::codec::validate_replayed_event(run, expected_seq, event)?;
    *expected = Some(crate::codec::next_seq(expected_seq)?);
    Ok(())
}

}
