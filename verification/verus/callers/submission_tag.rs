const CALLS: [&str; 2] = ["submission_tag::current", "submission_tag::publish"];

#[path = "crates/vb_storage/src/admission.rs"]
mod pin_admission {
pub(crate) fn submit_prepared_artifact(
    journal: &FjallJournal,
    artifact: AcceptedArtifact,
    policy: vb_core::RuntimePolicy,
) -> Result<AcceptedArtifact, JournalError> {
    if !submission_tag::publish(
        matches!(policy, vb_core::RuntimePolicy::Strict),
        is_strict_accepted_artifact_tag(classify_accepted_artifact(&artifact)),
    ) {
        return Err(JournalError::ArtifactMalformed);
    }

    let stamped = crate::journal::artifact_acceptance::issue_next_artifact_sequence(
        journal, artifact, policy,
    )?;

    verify_artifact_persisted(journal, stamped.digest)?;
    Ok(stamped)
}

fn verify_artifact_persisted(
    journal: &FjallJournal,
    digest: vb_core::WorkflowDigest,
) -> Result<(), JournalError> {
    let stored = journal
        .compiled_ir(digest)
        .map_err(|e| JournalError::CompiledIrReadback(Box::new(e)))?;
    if stored.is_none() {
        return Err(JournalError::ArtifactMalformed);
    }
    Ok(())
}
}

#[path = "crates/vb_storage/src/admission/payload_tag.rs"]
mod pin_payload_tag {
pub fn classify_accepted_artifact(artifact: &AcceptedArtifact) -> PayloadTag {
    let held = artifact.artifact_version;
    if super::submission_tag::current(
        held.major == CURRENT_IR_VERSION.major,
        held.minor == CURRENT_IR_VERSION.minor,
        held.patch == CURRENT_IR_VERSION.patch,
    ) {
        PayloadTag::AcceptedArtifact
    } else {
        PayloadTag::LegacyCompiledIr
    }
}

pub fn is_strict_accepted_artifact_tag(tag: PayloadTag) -> bool {
    matches!(tag, PayloadTag::AcceptedArtifact)
}
}
