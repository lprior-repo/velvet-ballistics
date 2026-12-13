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
    if artifact.artifact_version == CURRENT_IR_VERSION {
        PayloadTag::AcceptedArtifact
    } else {
        PayloadTag::LegacyCompiledIr
    }
}

#[must_use]
pub fn is_strict_accepted_artifact_tag(tag: PayloadTag) -> bool {
    matches!(tag, PayloadTag::AcceptedArtifact)
}
