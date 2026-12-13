use super::{CompiledNodeKind, WorkflowError, WorkflowParts};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledRetryPolicy {
    pub max_attempts: u16,
    pub delay_ms: u64,
}

impl CompiledRetryPolicy {
    pub const MAX_DELAY_MS: u64 = 4_294_967_295;
}

pub(super) fn validate(parts: &WorkflowParts) -> Result<(), WorkflowError> {
    for node in &parts.nodes {
        if let Some(policy) = node.retry
            && (!matches!(node.kind, CompiledNodeKind::Do { .. })
                || policy.max_attempts == 0
                || policy.max_attempts > crate::limits::MAX_RETRY_ATTEMPTS
                || policy.max_attempts > parts.resource_contract.max_retry_attempts
                || policy.delay_ms > CompiledRetryPolicy::MAX_DELAY_MS)
        {
            return Err(WorkflowError::RetryPolicy { step: node.id });
        }
    }
    Ok(())
}
