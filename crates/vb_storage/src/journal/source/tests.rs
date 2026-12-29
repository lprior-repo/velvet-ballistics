use crate::{
    admission::{AcceptedArtifact, VerificationProof, accepted_artifact_digest},
    compat::CURRENT_IR_VERSION,
    constants::DIGEST_BYTES,
    journal::FjallJournal,
    records::CompiledIrRecord,
    types::EventSeq,
};
use vb_core::WorkflowDigest;

fn make_unbound_artifact(source_digest: WorkflowDigest) -> AcceptedArtifact {
    let zero = WorkflowDigest::from_bytes([0u8; DIGEST_BYTES]);
    AcceptedArtifact {
        digest: zero,
        source_digest,
        policy_digest: WorkflowDigest::from_bytes([0x5A; DIGEST_BYTES]),
        ir: b"compiled ir bytes".to_vec(),
        verification: VerificationProof::new(zero, 15, false),
        accepted_at_seq: EventSeq::new(1),
        required_capabilities: Box::new([]),
        action_contracts: Box::new([]),
        artifact_version: CURRENT_IR_VERSION,
    }
}

fn make_bound_artifact(source_digest: WorkflowDigest) -> Result<AcceptedArtifact, String> {
    let mut artifact = make_unbound_artifact(source_digest);
    let digest = accepted_artifact_digest(&artifact)
        .map_err(|e| format!("accepted_artifact_digest failed: {e}"))?;
    artifact.digest = digest;
    artifact.verification.digest = digest;
    Ok(artifact)
}

fn open_temp_journal() -> Result<(tempfile::TempDir, FjallJournal), String> {
    let dir = tempfile::tempdir().map_err(|e| format!("tempdir failed: {e}"))?;
    let journal = FjallJournal::open(dir.path(), None).map_err(|e| format!("open failed: {e}"))?;
    Ok((dir, journal))
}

#[test]
fn compiled_ir_for_source_digest_ignores_raw_record_with_trailing_bytes() -> Result<(), String> {
    let (_dir, journal) = open_temp_journal()?;
    let source_digest = WorkflowDigest::from_bytes([0x41; DIGEST_BYTES]);
    let artifact = make_bound_artifact(source_digest)?;
    let mut ir =
        postcard::to_allocvec(&artifact).map_err(|e| format!("postcard encode failed: {e}"))?;
    ir.extend_from_slice(&[0xDE, 0xAD]);
    let raw_digest = WorkflowDigest::from_bytes(blake3::hash(&ir).into());
    let record = CompiledIrRecord {
        digest: raw_digest,
        ir,
    };
    journal
        .put_compiled_ir(&record)
        .map_err(|e| format!("put_compiled_ir failed: {e}"))?;

    let found = journal
        .compiled_ir_for_source_digest(source_digest)
        .map_err(|e| format!("compiled_ir_for_source_digest failed: {e}"))?;
    if found.is_some() {
        return Err(String::from(
            "raw compiled IR record with trailing bytes must not match as AcceptedArtifact",
        ));
    }
    Ok(())
}

#[test]
fn compiled_ir_for_source_digest_ignores_unbound_raw_artifact_record() -> Result<(), String> {
    let (_dir, journal) = open_temp_journal()?;
    let source_digest = WorkflowDigest::from_bytes([0x42; DIGEST_BYTES]);
    let artifact = make_unbound_artifact(source_digest);
    let ir =
        postcard::to_allocvec(&artifact).map_err(|e| format!("postcard encode failed: {e}"))?;
    let raw_digest = WorkflowDigest::from_bytes(blake3::hash(&ir).into());
    let record = CompiledIrRecord {
        digest: raw_digest,
        ir,
    };
    journal
        .put_compiled_ir(&record)
        .map_err(|e| format!("put_compiled_ir failed: {e}"))?;

    let found = journal
        .compiled_ir_for_source_digest(source_digest)
        .map_err(|e| format!("compiled_ir_for_source_digest failed: {e}"))?;
    if found.is_some() {
        return Err(String::from(
            "unbound raw compiled IR record must not match as AcceptedArtifact",
        ));
    }
    Ok(())
}

#[test]
fn compiled_ir_for_source_digest_returns_valid_bound_artifact() -> Result<(), String> {
    let (_dir, journal) = open_temp_journal()?;
    let source_digest = WorkflowDigest::from_bytes([0x43; DIGEST_BYTES]);
    let artifact = make_bound_artifact(source_digest)?;
    let ir =
        postcard::to_allocvec(&artifact).map_err(|e| format!("postcard encode failed: {e}"))?;
    let record = CompiledIrRecord {
        digest: artifact.digest,
        ir,
    };
    journal
        .put_compiled_ir(&record)
        .map_err(|e| format!("put_compiled_ir failed: {e}"))?;

    let found = journal
        .compiled_ir_for_source_digest(source_digest)
        .map_err(|e| format!("compiled_ir_for_source_digest failed: {e}"))?;
    if found.as_ref() != Some(&record) {
        return Err(format!("expected bound artifact record, got {found:?}"));
    }
    Ok(())
}

/// Each round has another workflow, so the artifacts lie in another order by their keys.
#[test]
fn an_artifact_is_found_under_the_policy_it_was_accepted_with()
-> Result<(), Box<dyn std::error::Error>> {
    use vb_core::RuntimePolicy::{Journaled, Relaxed, Strict};
    for round in 0..8_i64 {
        let (_dir, journal) = open_temp_journal()?;
        let workflow = crate::executor::issuance_test_support::constant_workflow(round)?;
        let accepted = [Strict, Journaled]
            .map(|policy| crate::submit_artifact_with_contracts(&journal, &workflow, policy, &[]));
        for (policy, accepted) in [Strict, Journaled].into_iter().zip(accepted) {
            let found = journal
                .compiled_ir_accepted_under(workflow.digest(), policy)?
                .ok_or("the workflow has an artifact")?;
            if postcard::from_bytes::<crate::AcceptedArtifact>(&found.ir)? != accepted? {
                return Err(format!("round {round}: {policy:?} got another artifact").into());
            }
        }
        if journal
            .compiled_ir_accepted_under(workflow.digest(), Relaxed)?
            .is_none()
        {
            return Err("the caller has to see why the artifact is refused".into());
        }
    }
    Ok(())
}

/// The keys are hashes, so an artifact can lie behind any number of other rows.
#[test]
fn an_artifact_is_found_behind_65_536_others() -> Result<(), Box<dyn std::error::Error>> {
    let (_dir, journal) = open_temp_journal()?;
    let (artifact, first) = (0_u8..=255)
        .map(|byte| make_bound_artifact(WorkflowDigest::from_bytes([byte; DIGEST_BYTES])))
        .filter_map(Result::ok)
        .map(|artifact| (artifact.digest.as_bytes().first().copied(), artifact))
        .filter_map(|(first, artifact)| Some((artifact, first?)))
        .max_by_key(|(_, first)| *first)
        .ok_or("no artifact")?;
    journal.put_compiled_ir(&CompiledIrRecord {
        digest: artifact.digest,
        ir: postcard::to_allocvec(&artifact)?,
    })?;
    let mut before = 0;
    for index in 0_u64.. {
        let ir = index.to_be_bytes().to_vec();
        let digest = WorkflowDigest::from_bytes(blake3::hash(&ir).into());
        journal.put_compiled_ir(&CompiledIrRecord { digest, ir })?;
        before += u32::from(digest.as_bytes().first().is_some_and(|byte| *byte < first));
        if before > 65_536 {
            break;
        }
    }
    let found = journal
        .compiled_ir_for_source_digest(artifact.source_digest)?
        .ok_or("the artifact is stored")?;
    if found.digest != artifact.digest {
        return Err("another artifact".into());
    }
    Ok(())
}

fn store(journal: &FjallJournal, artifact: &AcceptedArtifact, by: &str) -> Result<(), String> {
    let ir = postcard::to_allocvec(artifact).map_err(|error| error.to_string())?;
    let record = CompiledIrRecord {
        digest: artifact.digest,
        ir,
    };
    let mut batch = journal.batch();
    match by {
        "direct" => return journal.put_compiled_ir(&record).map_err(|e| e.to_string()),
        "batch" => batch.put_compiled_ir(&record),
        other => return Err(other.to_owned()),
    }
    .and_then(|()| batch.commit())
    .map_err(|error| error.to_string())
}

/// Regression: each lookup decoded every stored artifact. Now one that is damaged after
/// the first lookup is not read again, and every new artifact is still found, also when
/// a lookup came between its staging and its commit.
#[test]
fn a_lookup_reads_the_table_once_and_finds_what_is_stored_later() -> Result<(), String> {
    let (_dir, journal) = open_temp_journal()?;
    let workflow = |byte| WorkflowDigest::from_bytes([byte; DIGEST_BYTES]);
    let find = |byte| {
        journal
            .compiled_ir_for_source_digest(workflow(byte))
            .map(|found| found.map(|record| record.digest))
            .map_err(|error| error.to_string())
    };
    let other = make_bound_artifact(workflow(1))?;
    store(&journal, &other, "direct")?;
    check_assert_eq!(find(1)?, Some(other.digest));
    let key = crate::keys::compiled_ir_key(other.digest.as_bytes()).map_err(|e| e.to_string())?;
    journal
        .compiled_ir
        .insert(key, [0u8; 4])
        .map_err(|error| error.to_string())?;
    for (byte, by) in [(2, "direct"), (3, "batch")] {
        check_assert_eq!(find(byte)?, None);
        let artifact = make_bound_artifact(workflow(byte))?;
        store(&journal, &artifact, by)?;
        check_assert_eq!(find(byte)?, Some(artifact.digest), "{by}");
    }
    let staged = make_bound_artifact(workflow(4))?;
    let mut batch = journal.batch();
    batch
        .put_compiled_ir(&CompiledIrRecord {
            digest: staged.digest,
            ir: postcard::to_allocvec(&staged).map_err(|error| error.to_string())?,
        })
        .map_err(|error| error.to_string())?;
    check_assert_eq!(find(4)?, None);
    batch.commit().map_err(|error| error.to_string())?;
    check_assert_eq!(find(4)?, Some(staged.digest));
    Ok(())
}
