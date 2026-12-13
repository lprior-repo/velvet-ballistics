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
