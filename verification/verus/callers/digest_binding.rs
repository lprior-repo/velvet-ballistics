const CALLS: [&str; 3] = ["digest_binding::newer", "digest_binding::candidate", "digest_binding::bound_artifact"];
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
    fn newest_artifact(
        &self,
        source_digest: vb_core::WorkflowDigest,
        fit: impl Fn(&crate::admission::AcceptedArtifact) -> Fit,
    ) -> Result<Option<CompiledIrRecord>, JournalError> {
        let mut best: Option<((Fit, EventSeq), CompiledIrRecord)> = None;
        for guard in self.compiled_ir.iter() {
            let (key, value) = guard.into_inner()?;
            let key_digest = compiled_ir_digest_from_key(key.as_ref())?;
            let (_, record) = decode_record::<CompiledIrRecord>(
                value.as_ref(),
                MAGIC_COMPILED_ARTIFACT,
                MAX_COMPILED_IR_BYTES,
            )?;
            validate_compiled_ir_read(key_digest, &record)?;
            let Some(artifact) = bound_artifact(&record, source_digest)? else {
                continue;
            };
            let rank = (fit(&artifact), artifact.accepted_at_seq);
            if best.as_ref().is_none_or(|(held, _)| {
                held.0 < rank.0
                    || (held.0 == rank.0
                        && crate::digest_binding::newer(held.1.get(), rank.1.get()))
            }) {
                best = Some((rank, record));
            }
        }
        Ok(best.map(|(_, record)| record))
    }
}

fn bound_artifact(
    record: &CompiledIrRecord,
    source_digest: vb_core::WorkflowDigest,
) -> Result<Option<crate::admission::AcceptedArtifact>, JournalError> {
    let Ok((artifact, trailing)) =
        postcard::take_from_bytes::<crate::admission::AcceptedArtifact>(record.ir.as_slice())
    else {
        return Ok(None);
    };
    let bound = crate::digest_binding::candidate(
        trailing.is_empty(),
        artifact.source_digest == source_digest,
        artifact.digest == record.digest,
        artifact.verification.digest == record.digest,
    ) && crate::admission::accepted_artifact_digest(&artifact)? == record.digest;
    Ok(bound.then_some(artifact))
}
}
