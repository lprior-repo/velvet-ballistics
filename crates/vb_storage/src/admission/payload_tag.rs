#![forbid(unsafe_code)]

use super::AcceptedArtifact;
use crate::compat::CURRENT_IR_VERSION;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PayloadTag {
    AcceptedArtifact,
    RawWorkflowParts,
    LegacyCompiledIr,
    Malformed,
}

#[must_use]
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

#[must_use]
pub fn is_strict_accepted_artifact_tag(tag: PayloadTag) -> bool {
    matches!(tag, PayloadTag::AcceptedArtifact)
}
