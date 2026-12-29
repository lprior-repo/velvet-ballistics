use crate::{
    codec::encode_record,
    constants::{
        DIGEST_KEY_BYTES, MAGIC_COMPILED_ARTIFACT, MAGIC_WORKFLOW_SOURCE, MAX_COMPILED_IR_BYTES,
        MAX_WORKFLOW_SOURCE_BYTES, PREFIX_COMPILED_IR,
    },
    error::JournalError,
    journal::FjallJournal,
    journal::admission::{verify_compiled_ir_record_digest, verify_content_digest},
    keys::{compiled_ir_key, decode_storage_key, workflow_source_key},
    records::{CompiledIrRecord, RecordKind, WorkflowSourceRecord},
    types::{EventSeq, StorageKey},
};

impl FjallJournal {
    pub fn put_workflow_source(&self, record: &WorkflowSourceRecord) -> Result<(), JournalError> {
        verify_content_digest(&record.source, &record.digest.as_bytes())?;
        let key = workflow_source_key(record.digest.as_bytes())?;
        let value = encode_record(
            MAGIC_WORKFLOW_SOURCE,
            RecordKind::WorkflowSource,
            0,
            record,
            MAX_WORKFLOW_SOURCE_BYTES,
        )?;
        self.workflow_source.insert(key.to_vec(), value)?;
        Ok(())
    }

    pub fn workflow_source(
        &self,
        digest: vb_core::WorkflowDigest,
    ) -> Result<Option<WorkflowSourceRecord>, JournalError> {
        let key = workflow_source_key(digest.as_bytes())?;
        self.decode_optional_with(
            &self.workflow_source,
            key.as_slice(),
            MAGIC_WORKFLOW_SOURCE,
            MAX_WORKFLOW_SOURCE_BYTES,
            |_envelope, record| validate_workflow_source_read(digest, record),
        )
    }

    pub fn put_compiled_ir(&self, record: &CompiledIrRecord) -> Result<(), JournalError> {
        verify_compiled_ir_record_digest(record)?;
        self.announce_artifact(record.digest)?;
        let key = compiled_ir_key(record.digest.as_bytes())?;
        let value = encode_record(
            MAGIC_COMPILED_ARTIFACT,
            RecordKind::CompiledIr,
            0,
            record,
            MAX_COMPILED_IR_BYTES,
        )?;
        self.compiled_ir.insert(key.to_vec(), value)?;
        Ok(())
    }

    pub fn compiled_ir(
        &self,
        digest: vb_core::WorkflowDigest,
    ) -> Result<Option<CompiledIrRecord>, JournalError> {
        #[cfg(test)]
        if self.consume_compiled_ir_readback_failure_for_test() {
            return Ok(None);
        }
        self.stored_compiled_ir(digest)
    }

    pub(super) fn stored_compiled_ir(
        &self,
        digest: vb_core::WorkflowDigest,
    ) -> Result<Option<CompiledIrRecord>, JournalError> {
        let key = compiled_ir_key(digest.as_bytes())?;
        self.decode_optional_with(
            &self.compiled_ir,
            key.as_slice(),
            MAGIC_COMPILED_ARTIFACT,
            MAX_COMPILED_IR_BYTES,
            |_envelope, record| validate_compiled_ir_read(digest, record),
        )
    }

    /// Prefer the latest viable artifact. Distinct pins tied for first require
    /// a more specific lookup rather than a choice based on index order.
    pub fn compiled_ir_for_source_digest(
        &self,
        source_digest: vb_core::WorkflowDigest,
    ) -> Result<Option<CompiledIrRecord>, JournalError> {
        self.newest_artifact(source_digest, |_| Fit::default())
    }

    /// A workflow can be accepted under several policies, each with its own artifact. This
    /// returns the last one accepted under `policy`. Without one it returns another artifact
    /// of the workflow, so that the caller can say why it is refused.
    pub fn compiled_ir_accepted_under(
        &self,
        source_digest: vb_core::WorkflowDigest,
        policy: vb_core::RuntimePolicy,
    ) -> Result<Option<CompiledIrRecord>, JournalError> {
        self.newest_artifact(source_digest, |artifact| Fit {
            policy: accepted_under(&artifact.verification.evidence) == Some(policy),
            contracts: false,
            ..Fit::default()
        })
    }

    /// The same for a run that brings `contracts`: a workflow is accepted again when the
    /// contract of an action changes, and the artifact of the other contracts stays.
    pub fn compiled_ir_accepted_for(
        &self,
        source_digest: vb_core::WorkflowDigest,
        policy: vb_core::RuntimePolicy,
        contracts: &[vb_core::ActionContract],
    ) -> Result<Option<CompiledIrRecord>, JournalError> {
        self.newest_artifact(source_digest, |artifact| Fit {
            policy: accepted_under(&artifact.verification.evidence) == Some(policy),
            contracts: artifact.action_contracts.as_ref() == contracts,
            ..Fit::default()
        })
    }

    fn newest_artifact(
        &self,
        source_digest: vb_core::WorkflowDigest,
        fit: impl Fn(&crate::admission::AcceptedArtifact) -> Fit,
    ) -> Result<Option<CompiledIrRecord>, JournalError> {
        let mut best: Option<((Fit, EventSeq), CompiledIrRecord)> = None;
        let mut ambiguous = false;
        let pins = self.artifacts_of(source_digest)?;
        let contested = pins.len() > 1;
        for digest in pins {
            let Some(record) = self.stored_compiled_ir(digest)? else {
                continue;
            };
            let Some(artifact) = bound_artifact(&record, Some(source_digest))? else {
                continue;
            };
            let mut suitability = fit(&artifact);
            suitability.viable = !contested || viable_candidate(&artifact);
            let rank = (suitability, artifact.accepted_at_seq);
            if best.as_ref().is_none_or(|(held, _)| {
                held.0 < rank.0
                    || (held.0 == rank.0
                        && crate::digest_binding::newer(held.1.get(), rank.1.get()))
            }) {
                best = Some((rank, record));
                ambiguous = false;
            } else if best
                .as_ref()
                .is_some_and(|(held, pin)| *held == rank && pin.digest != record.digest)
            {
                ambiguous = true;
            }
        }
        // A later, better match can resolve a tie among lower-ranked pins.
        if ambiguous {
            return Err(JournalError::ArtifactMalformed);
        }
        Ok(best.map(|(_, record)| record))
    }
}

/// How well an artifact suits a run. The policy counts first: under another one the run is
/// refused whatever the contracts are.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Fit {
    policy: bool,
    contracts: bool,
    viable: bool,
}

// This ranks alternatives, never authorizes a run. Only the executor catalog
// can check packed evidence, so leave those candidates for runtime admission.
fn viable_candidate(artifact: &crate::admission::AcceptedArtifact) -> bool {
    use vb_core::artifact::ArtifactEvidence;
    match &artifact.verification.evidence {
        ArtifactEvidence::Packed(_) => true,
        ArtifactEvidence::Verified(_) => {
            crate::admission::verify_accepted_artifact(artifact).is_ok()
        }
        ArtifactEvidence::Unverified => false,
    }
}

fn accepted_under(
    evidence: &vb_core::artifact::ArtifactEvidence,
) -> Option<vb_core::RuntimePolicy> {
    use vb_core::artifact::ArtifactEvidence;
    match evidence {
        ArtifactEvidence::Verified(evidence) => Some(evidence.admission_policy),
        ArtifactEvidence::Packed(evidence) => Some(evidence.base.admission_policy),
        ArtifactEvidence::Unverified => None,
    }
}

/// The artifact in `record`, if there is one, it is bound to its key and, when a workflow
/// is given, it belongs to that workflow.
pub(super) fn bound_artifact(
    record: &CompiledIrRecord,
    workflow: Option<vb_core::WorkflowDigest>,
) -> Result<Option<crate::admission::AcceptedArtifact>, JournalError> {
    let Ok((artifact, trailing)) =
        postcard::take_from_bytes::<crate::admission::AcceptedArtifact>(record.ir.as_slice())
    else {
        return Ok(None);
    };
    let bound = crate::digest_binding::candidate(
        trailing.is_empty(),
        workflow.is_none_or(|wanted| artifact.source_digest == wanted),
        artifact.digest == record.digest,
        artifact.verification.digest == record.digest,
    ) && crate::admission::accepted_artifact_digest(&artifact)? == record.digest;
    Ok(bound.then_some(artifact))
}

fn validate_workflow_source_read(
    requested_digest: vb_core::WorkflowDigest,
    record: &WorkflowSourceRecord,
) -> Result<(), JournalError> {
    let expected = requested_digest.as_bytes();
    let identity = record.digest.as_bytes() == expected;
    let content = identity && verify_content_digest(record.source.as_slice(), &expected).is_ok();
    if crate::row_binding::bound(identity, content) {
        Ok(())
    } else {
        Err(JournalError::PayloadDigestMismatch)
    }
}

pub(super) fn validate_compiled_ir_read(
    requested_digest: vb_core::WorkflowDigest,
    record: &CompiledIrRecord,
) -> Result<(), JournalError> {
    let identity = record.digest.as_bytes() == requested_digest.as_bytes();
    let verified = identity
        .then(|| verify_compiled_ir_record_digest(record))
        .transpose()?;
    if crate::row_binding::bound(identity, verified.is_some()) {
        Ok(())
    } else {
        Err(JournalError::PayloadDigestMismatch)
    }
}

pub(super) fn compiled_ir_digest_from_key(
    key: &[u8],
) -> Result<vb_core::WorkflowDigest, JournalError> {
    match decode_storage_key(key) {
        Ok(StorageKey::CompiledIr { digest }) => Ok(vb_core::WorkflowDigest::from_bytes(digest)),
        Ok(_) | Err(_) => Err(JournalError::MalformedKeyspaceRow {
            prefix: PREFIX_COMPILED_IR,
            expected_len: DIGEST_KEY_BYTES,
            actual_len: key.len(),
        }),
    }
}

#[cfg(test)]
mod tests {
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
        let journal =
            FjallJournal::open(dir.path(), None).map_err(|e| format!("open failed: {e}"))?;
        Ok((dir, journal))
    }

    #[test]
    fn compiled_ir_for_source_digest_ignores_raw_record_with_trailing_bytes() -> Result<(), String>
    {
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
            let accepted = [Strict, Journaled].map(|policy| {
                crate::submit_artifact_with_contracts(&journal, &workflow, policy, &[])
            });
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
        assert_eq!(find(1)?, Some(other.digest));
        let key =
            crate::keys::compiled_ir_key(other.digest.as_bytes()).map_err(|e| e.to_string())?;
        journal
            .compiled_ir
            .insert(key, [0u8; 4])
            .map_err(|error| error.to_string())?;
        for (byte, by) in [(2, "direct"), (3, "batch")] {
            assert_eq!(find(byte)?, None);
            let artifact = make_bound_artifact(workflow(byte))?;
            store(&journal, &artifact, by)?;
            assert_eq!(find(byte)?, Some(artifact.digest), "{by}");
        }
        let staged = make_bound_artifact(workflow(4))?;
        let mut batch = journal.batch();
        batch
            .put_compiled_ir(&CompiledIrRecord {
                digest: staged.digest,
                ir: postcard::to_allocvec(&staged).map_err(|error| error.to_string())?,
            })
            .map_err(|error| error.to_string())?;
        assert_eq!(find(4)?, None);
        batch.commit().map_err(|error| error.to_string())?;
        assert_eq!(find(4)?, Some(staged.digest));
        Ok(())
    }
}

#[test]
fn artifact_key_and_content_boundaries() -> Result<(), Box<dyn std::error::Error>> {
    for byte in 0..=u8::MAX {
        let content = vec![byte; usize::from(byte)];
        let mut hash = blake3::Hasher::new();
        for chunk in content.chunks(7) {
            hash.update(chunk);
        }
        let mut digest = *hash.finalize().as_bytes();
        verify_content_digest(&content, &digest)?;
        let key = compiled_ir_key(digest)?;
        if compiled_ir_digest_from_key(&key)?.as_bytes() != digest
            || compiled_ir_digest_from_key(&workflow_source_key(digest)?).is_ok()
            || compiled_ir_digest_from_key(key.get(1..).ok_or("key suffix")?).is_ok()
        {
            return Err("compiled artifact key".into());
        }
        *digest
            .get_mut(usize::from(byte) % 32)
            .ok_or("digest byte")? ^= 1;
        if verify_content_digest(&content, &digest).is_ok() {
            return Err("wrong content digest accepted".into());
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "source_selection_tests.rs"]
mod source_selection_tests;
