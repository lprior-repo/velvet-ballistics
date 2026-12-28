use std::num::NonZeroU64;

use crate::admission::AcceptedArtifact;
use crate::admission::bind_artifact_digest;
use crate::constants::MAGIC_COMPILED_ARTIFACT;
use crate::constants::MAX_COMPILED_IR_BYTES;
use crate::error::JournalError;
use crate::journal::FjallJournal;
use crate::journal::admission::verify_compiled_ir_record_digest;
use crate::keys::compiled_ir_key;
use crate::records::CompiledIrRecord;
use crate::records::RecordKind;
use crate::types::EventSeq;
use vb_core::RuntimePolicy;

mod numbering;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct IssuedArtifactSequence(std::num::NonZeroU64);

impl IssuedArtifactSequence {
    #[inline]
    fn new(value: u64) -> Result<Self, JournalError> {
        let nz = NonZeroU64::new(value).ok_or(JournalError::SequenceOverflow)?;
        Ok(Self(nz))
    }

    #[inline]
    pub(crate) fn to_event_seq(self) -> EventSeq {
        EventSeq::new(self.0.get())
    }
}

pub(crate) const LAST_ISSUED_KEY: &[u8] = b"last_issued";

fn read_counter(journal: &FjallJournal) -> Result<u64, JournalError> {
    let counter = journal
        .artifact_acceptance
        .get(LAST_ISSUED_KEY)?
        .map(|value| decode_counter_value(&value))
        .transpose()?;
    Ok(numbering::last_issued(counter))
}

fn decode_counter_value(value: &[u8]) -> Result<u64, JournalError> {
    if value.len() != 8 {
        return Err(JournalError::MalformedKeyspaceRow {
            prefix: 0,
            expected_len: 8,
            actual_len: value.len(),
        });
    }
    let bytes: [u8; 8] = value
        .try_into()
        .map_err(|_| JournalError::MalformedKeyspaceRow {
            prefix: 0,
            expected_len: 8,
            actual_len: value.len(),
        })?;
    Ok(u64::from_be_bytes(bytes))
}

fn encode_counter_value(value: u64) -> [u8; 8] {
    value.to_be_bytes()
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

fn encode_record(stamped: &AcceptedArtifact) -> Result<(CompiledIrRecord, Vec<u8>), JournalError> {
    let ir = postcard::to_allocvec(stamped).map_err(JournalError::PostcardEncodeFailed)?;
    let record = CompiledIrRecord {
        digest: stamped.digest,
        ir,
    };
    verify_compiled_ir_record_digest(&record)?;
    let encoded = crate::codec::encode_record(
        MAGIC_COMPILED_ARTIFACT,
        RecordKind::CompiledIr,
        0,
        &record,
        MAX_COMPILED_IR_BYTES,
    )?;
    Ok((record, encoded))
}

fn build_batch(
    journal: &FjallJournal,
    next: u64,
    stamped: &AcceptedArtifact,
    encoded: &[u8],
) -> Result<fjall::OwnedWriteBatch, JournalError> {
    let mut batch = journal.database.batch();
    let counter_value = encode_counter_value(next);
    batch.insert(
        &journal.artifact_acceptance,
        LAST_ISSUED_KEY,
        counter_value.as_ref(),
    );
    let artifact_key = compiled_ir_key(stamped.digest.as_bytes())?;
    journal.announce_artifact(stamped.digest)?;
    batch.insert(&journal.compiled_ir, artifact_key, encoded);
    Ok(batch)
}

fn commit_batch(
    journal: &FjallJournal,
    batch: fjall::OwnedWriteBatch,
    policy: RuntimePolicy,
) -> Result<(), JournalError> {
    let strict = policy == RuntimePolicy::Strict;
    #[cfg(test)]
    if strict && journal.consume_persist_failure_for_test() {
        return Err(JournalError::StrictDurabilityFailed);
    }
    #[cfg(test)]
    if journal.consume_batch_commit_failure_for_test() {
        return Err(JournalError::Fjall(fjall::Error::Io(
            std::io::Error::other("injected batch commit failure (test hook)"),
        )));
    }
    if strict {
        journal.disk.commit_synced(batch)?;
    } else {
        batch.commit()?;
    }
    Ok(())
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

pub(crate) fn issue_next_artifact_sequence(
    journal: &FjallJournal,
    artifact: AcceptedArtifact,
    policy: RuntimePolicy,
) -> Result<AcceptedArtifact, JournalError> {
    issue_artifact(journal, artifact, policy)
}

pub(crate) fn prepare_artifact_with_sequence(
    journal: &FjallJournal,
    artifact: AcceptedArtifact,
) -> Result<(u64, AcceptedArtifact), JournalError> {
    prepare_artifact(read_counter(journal)?, artifact)
}

#[test]
fn counter_octets_and_width() -> Result<(), Box<dyn std::error::Error>> {
    for lane in 0..8 {
        for byte in 0..=u8::MAX {
            let mut reference = [0u8; 8];
            *reference.get_mut(lane).ok_or("counter lane")? = byte;
            let value = reference.iter().fold(0u64, |n, b| n * 256 + u64::from(*b));
            if encode_counter_value(value) != reference
                || decode_counter_value(&reference)? != value
            {
                return Err("counter byte order".into());
            }
        }
    }
    for width in 0..=16 {
        if decode_counter_value(&vec![0; width]).is_ok() != (width == 8) {
            return Err("wrong counter width".into());
        }
    }
    Ok(())
}
