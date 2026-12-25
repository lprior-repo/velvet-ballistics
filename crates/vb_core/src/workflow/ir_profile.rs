#![forbid(unsafe_code)]

use super::{CompiledNodeKind, WorkflowError, WorkflowParts};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkflowIrProfile {
    LegacyV2,
    ConcurrentV3,
}

pub(super) fn validate_profile(
    parts: &WorkflowParts,
    profile: WorkflowIrProfile,
) -> Result<(), WorkflowError> {
    if profile == WorkflowIrProfile::ConcurrentV3 {
        return Ok(());
    }

    let offender = parts.nodes.iter().find(|node| is_concurrent(&node.kind));
    if let Some(node) = offender {
        return Err(WorkflowError::ConcurrentProfileRequired { step: node.id });
    }

    Ok(())
}

fn is_concurrent(kind: &CompiledNodeKind) -> bool {
    matches!(
        kind,
        CompiledNodeKind::ForEachConcurrentStart { .. }
            | CompiledNodeKind::TogetherConcurrentStart { .. }
            | CompiledNodeKind::FirstSuccessStart { .. }
            | CompiledNodeKind::ConcurrentLaneEnd { .. }
            | CompiledNodeKind::ConcurrentGroupJoin { .. }
    )
}

/// The profile an untrusted parts value declares by its node kinds. This is
/// the same classification the accepted-artifact verifier applies, so every
/// decoder that reads an accepted artifact picks the same constructor.
#[must_use]
pub fn profile_for_parts(parts: &WorkflowParts) -> WorkflowIrProfile {
    if parts.nodes.iter().any(|node| is_concurrent(&node.kind)) {
        WorkflowIrProfile::ConcurrentV3
    } else {
        WorkflowIrProfile::LegacyV2
    }
}

/// Construct a checked workflow with the profile its node kinds require.
///
/// # Errors
///
/// Returns the constructor error for the selected profile.
pub fn try_from_parts_detected(
    parts: WorkflowParts,
) -> Result<super::CompiledWorkflow, WorkflowError> {
    match profile_for_parts(&parts) {
        WorkflowIrProfile::LegacyV2 => super::CompiledWorkflow::try_from_parts(parts),
        WorkflowIrProfile::ConcurrentV3 => {
            super::CompiledWorkflow::try_from_concurrent_parts(parts)
        }
    }
}
