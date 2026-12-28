const CALLS: [&str; 3] = ["digest_binding::may_scan", "digest_binding::candidate", "digest_binding::bound_artifact"];
#[path = "crates/vb_storage/src/journal/admission.rs"]
mod admission {
pub(crate) fn verify_compiled_ir_record_digest(
    record: &CompiledIrRecord,
) -> Result<(), JournalError> {
    if verify_content_digest(&record.ir, &record.digest.as_bytes()).is_ok() {
        return Ok(());
    }

    let (artifact, trailing) = postcard::take_from_bytes::<AcceptedArtifact>(&record.ir)
        .map_err(|_| JournalError::PayloadDigestMismatch)?;
    if !trailing.is_empty() {
        return Err(JournalError::PayloadDigestMismatch);
    }
    let digest = accepted_artifact_digest(&artifact)?;
    if crate::digest_binding::bound_artifact(
        digest == record.digest,
        artifact.digest == record.digest,
        artifact.verification.digest == record.digest,
    ) {
        Ok(())
    } else {
        Err(JournalError::PayloadDigestMismatch)
    }
}
}
#[path = "crates/vb_storage/src/journal/source.rs"]
mod source {
impl FjallJournal {
    pub fn compiled_ir_for_source_digest(
        &self,
        source_digest: vb_core::WorkflowDigest,
    ) -> Result<Option<CompiledIrRecord>, JournalError> {
        let mut scanned = 0usize;
        for guard in self.compiled_ir.iter() {
            if !crate::digest_binding::may_scan(scanned, MAX_COMPILED_IR_SOURCE_DIGEST_SCAN_RECORDS)
            {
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
            if crate::digest_binding::candidate(
                trailing.is_empty(),
                artifact.source_digest == source_digest,
                artifact.digest == record.digest,
                artifact.verification.digest == record.digest,
            ) && crate::admission::accepted_artifact_digest(&artifact)? == record.digest
            {
                return Ok(Some(record));
            }
        }
        Ok(None)
    }
}
}
