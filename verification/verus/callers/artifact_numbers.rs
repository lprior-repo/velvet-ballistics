const CALLS: [&str; 2] = ["numbering::last_issued", "numbering::next_number"];

#[path = "crates/vb_storage/src/journal/artifact_acceptance.rs"]
mod artifact_acceptance {
fn read_counter(journal: &FjallJournal) -> Result<u64, JournalError> {
    let counter = journal
        .artifact_acceptance
        .get(LAST_ISSUED_KEY)?
        .map(|value| decode_counter_value(&value))
        .transpose()?;
    Ok(numbering::last_issued(counter))
}

fn prepare_artifact(
    last: u64,
    artifact: AcceptedArtifact,
) -> Result<(u64, AcceptedArtifact), JournalError> {
    let next = numbering::next_number(last).ok_or(JournalError::SequenceOverflow)?;
    let seq = IssuedArtifactSequence::new(next)?;
    let mut stamped = artifact;
    stamped.accepted_at_seq = seq.to_event_seq();
    bind_artifact_digest(&mut stamped)?;
    Ok((next, stamped))
}

fn issue_artifact(
    journal: &FjallJournal,
    artifact: AcceptedArtifact,
    policy: RuntimePolicy,
) -> Result<AcceptedArtifact, JournalError> {
    let _write_guard = journal
        .write_lock
        .lock()
        .map_err(|_| JournalError::WriteLockPoisoned)?;

    let (next, stamped) = prepare_artifact_with_sequence(journal, artifact)?;
    let (_record, encoded) = encode_record(&stamped)?;
    let batch = build_batch(journal, next, &stamped, &encoded)?;
    commit_batch(journal, batch, policy)?;

    Ok(stamped)
}

pub(crate) fn prepare_artifact_with_sequence(
    journal: &FjallJournal,
    artifact: AcceptedArtifact,
) -> Result<(u64, AcceptedArtifact), JournalError> {
    prepare_artifact(read_counter(journal)?, artifact)
}

}
