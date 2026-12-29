use super::*;
use crate::{
    BlobRecord, CompiledIrRecord, EventSeq, IndexStatusState, JournalError, JournalEvent,
    RunHeaderRecord, WorkflowSourceRecord, constants::*, recovery::RunSnapshot,
};
use vb_core::{RunId, SlotIdx, StepIdx, WorkflowDigest, WorkflowId};

pub(super) fn temp_journal() -> crate::test_assertions::TestResult<(tempfile::TempDir, FjallJournal)>
{
    let temp = tempfile::tempdir()?;
    let journal = FjallJournal::open(temp.path(), None)?;
    Ok((temp, journal))
}

fn make_event(run: RunId, seq: u64) -> JournalEvent {
    JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(seq),
        workflow: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
    }
}

fn make_step_started(run: RunId, seq: u64, step: u16) -> JournalEvent {
    JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::new(step),
        attempt: 1,
    }
}

fn corrupt_magic_preserving_crc(value: &mut [u8]) -> crate::test_assertions::TestResult {
    let magic_bytes = 0xDEAD_BEEFu32.to_le_bytes();
    value
        .get_mut(..4)
        .ok_or("missing magic field")?
        .copy_from_slice(&magic_bytes);
    let checksum = crc32c::crc32c(
        value
            .get(..CRC_OFFSET)
            .ok_or("value fixture index out of range")?,
    );
    let crc_bytes = checksum.to_le_bytes();
    value
        .get_mut(CRC_OFFSET..CRC_OFFSET + 4)
        .ok_or("missing CRC field")?
        .copy_from_slice(&crc_bytes);
    Ok(())
}

fn accepted_artifact_record_for_source(
    source_digest: WorkflowDigest,
) -> Result<CompiledIrRecord, JournalError> {
    let zero_digest = WorkflowDigest::from_bytes([0; DIGEST_BYTES]);
    let mut artifact = crate::admission::AcceptedArtifact {
        digest: zero_digest,
        source_digest,
        policy_digest: WorkflowDigest::from_bytes([0xA5; DIGEST_BYTES]),
        ir: b"compiled ir payload".to_vec(),
        verification: crate::admission::VerificationProof::new(zero_digest, 15, false),
        accepted_at_seq: EventSeq::new(0),
        required_capabilities: Box::new([]),
        action_contracts: Box::new([]),
        artifact_version: crate::compat::CURRENT_IR_VERSION,
    };
    let digest = crate::admission::accepted_artifact_digest(&artifact)?;
    artifact.digest = digest;
    artifact.verification.digest = digest;
    let ir = postcard::to_allocvec(&artifact).map_err(JournalError::PostcardEncodeFailed)?;
    Ok(CompiledIrRecord { digest, ir })
}

include!("tests/roundtrips_and_read_rejections.rs");
include!("tests/isolation_ordering_and_duplicates.rs");
include!("tests/digests_snapshots_headers_and_indexes.rs");
include!("tests/edge_cases_and_header_validation.rs");
include!("tests/snapshot_tail_replay_and_boundaries.rs");
include!("tests/snapshot_corrupt_bdd_tests.rs");
include!("tests/snapshot_corruption_property_tests.rs");
include!("tests/snapshot_corrupt_persist_reopen_tests.rs");
include!("tests/durability_close_and_replay.rs");

mod journal_snapshot;
