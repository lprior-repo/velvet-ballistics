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

fn bound_artifact(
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
}
