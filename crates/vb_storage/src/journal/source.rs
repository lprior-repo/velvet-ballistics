use crate::{
    codec::{decode_record, encode_record},
    constants::{
        DIGEST_KEY_BYTES, MAGIC_COMPILED_ARTIFACT, MAGIC_WORKFLOW_SOURCE, MAX_COMPILED_IR_BYTES,
        MAX_WORKFLOW_SOURCE_BYTES, PREFIX_COMPILED_IR,
    },
    error::JournalError,
    journal::FjallJournal,
    journal::admission::{verify_compiled_ir_record_digest, verify_content_digest},
    keys::{compiled_ir_key, decode_storage_key, workflow_source_key},
    records::{CompiledIrRecord, RecordKind, WorkflowSourceRecord},
    types::StorageKey,
};

const MAX_COMPILED_IR_SOURCE_DIGEST_SCAN_RECORDS: usize = 65_536;

impl FjallJournal {
    /// Stores immutable workflow source bytes by digest.
    ///
    /// The source bytes are verified against the claimed digest before storage.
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

    /// Loads workflow source bytes by digest.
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

    /// Stores compiled IR bytes by digest.
    ///
    /// The IR bytes are verified against the claimed digest before storage so
    /// a forged `CompiledIrRecord { digest, ir }` cannot be persisted under
    /// the digest key (master §18 invariant 8: digest↔content binding).
    pub fn put_compiled_ir(&self, record: &CompiledIrRecord) -> Result<(), JournalError> {
        verify_compiled_ir_record_digest(record)?;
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

    /// Loads compiled IR bytes by digest.
    pub fn compiled_ir(
        &self,
        digest: vb_core::WorkflowDigest,
    ) -> Result<Option<CompiledIrRecord>, JournalError> {
        // SA-009: test-only hook forces the readback to report the artifact
        // as missing even when the underlying LSM still holds it.
        #[cfg(test)]
        if self.consume_compiled_ir_readback_failure_for_test() {
            return Ok(None);
        }
        let key = compiled_ir_key(digest.as_bytes())?;
        self.decode_optional_with(
            &self.compiled_ir,
            key.as_slice(),
            MAGIC_COMPILED_ARTIFACT,
            MAX_COMPILED_IR_BYTES,
            |_envelope, record| validate_compiled_ir_read(digest, record),
        )
    }

    /// Loads an accepted-artifact compiled IR record by the workflow/source digest.
    ///
    /// Compiled IR records are content-addressed by their artifact digest. Runtime
    /// events and run headers carry the workflow digest, so operator/IPC cold paths
    /// need a bounded fallback that resolves an accepted artifact whose
    /// `source_digest` matches that workflow digest without weakening the primary
    /// digest↔payload binding. Direct raw `WorkflowParts` records are ignored by
    /// this method because they do not carry a source-digest envelope.
    pub fn compiled_ir_for_source_digest(
        &self,
        source_digest: vb_core::WorkflowDigest,
    ) -> Result<Option<CompiledIrRecord>, JournalError> {
        let mut scanned = 0usize;
        for guard in self.compiled_ir.iter() {
            if scanned >= MAX_COMPILED_IR_SOURCE_DIGEST_SCAN_RECORDS {
                return Ok(None);
            }
            scanned = scanned.saturating_add(1);

            let (key, value) = guard.into_inner()?;
            let key_digest = compiled_ir_digest_from_key(key.as_ref())?;
            let (_, record) = decode_record::<CompiledIrRecord>(
                value.as_ref(),
                MAGIC_COMPILED_ARTIFACT,
                MAX_COMPILED_IR_BYTES,
            )?;
            validate_compiled_ir_read(key_digest, &record)?;
            let (artifact, trailing) = match postcard::take_from_bytes::<
                crate::admission::AcceptedArtifact,
            >(record.ir.as_slice())
            {
                Ok(decoded) => decoded,
                Err(_) => continue,
            };
            if !trailing.is_empty() {
                continue;
            }
            if artifact.source_digest == source_digest
                && artifact.digest == record.digest
                && artifact.verification.digest == record.digest
                && crate::admission::accepted_artifact_digest(&artifact)? == record.digest
            {
                return Ok(Some(record));
            }
        }
        Ok(None)
    }
}

fn validate_workflow_source_read(
    requested_digest: vb_core::WorkflowDigest,
    record: &WorkflowSourceRecord,
) -> Result<(), JournalError> {
    let expected = requested_digest.as_bytes();
    if record.digest.as_bytes() != expected {
        return Err(JournalError::PayloadDigestMismatch);
    }
    verify_content_digest(record.source.as_slice(), &expected)
}

fn validate_compiled_ir_read(
    requested_digest: vb_core::WorkflowDigest,
    record: &CompiledIrRecord,
) -> Result<(), JournalError> {
    if record.digest.as_bytes() != requested_digest.as_bytes() {
        return Err(JournalError::PayloadDigestMismatch);
    }
    verify_compiled_ir_record_digest(record)
}

fn compiled_ir_digest_from_key(key: &[u8]) -> Result<vb_core::WorkflowDigest, JournalError> {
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
}
