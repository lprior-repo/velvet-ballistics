#![forbid(unsafe_code)]

use vb_core::{ActionId, StepIdx, WorkflowDigest};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DigestPair {
    pub expected: WorkflowDigest,
    pub found: WorkflowDigest,
}

impl DigestPair {
    #[must_use]
    pub const fn new(expected: WorkflowDigest, found: WorkflowDigest) -> Self {
        Self { expected, found }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionAbiDigestComparison {
    pub action_id: ActionId,
    pub digest: DigestPair,
}

impl ActionAbiDigestComparison {
    #[must_use]
    pub const fn new(action_id: ActionId, expected: WorkflowDigest, found: WorkflowDigest) -> Self {
        Self {
            action_id,
            digest: DigestPair::new(expected, found),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PolicyDigestComparison {
    pub step: StepIdx,
    pub digest: DigestPair,
}

impl PolicyDigestComparison {
    #[must_use]
    pub const fn new(step: StepIdx, expected: WorkflowDigest, found: WorkflowDigest) -> Self {
        Self {
            step,
            digest: DigestPair::new(expected, found),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FullDigestEvidence<'a> {
    action_abi: &'a [ActionAbiDigestComparison],
    policy: &'a [PolicyDigestComparison],
}

impl<'a> FullDigestEvidence<'a> {
    #[must_use]
    pub const fn new(
        action_abi: &'a [ActionAbiDigestComparison],
        policy: &'a [PolicyDigestComparison],
    ) -> Self {
        Self { action_abi, policy }
    }

    #[must_use]
    pub const fn no_contracts() -> Self {
        Self {
            action_abi: &[],
            policy: &[],
        }
    }

    #[must_use]
    pub const fn action_abi_only(action_abi: &'a [ActionAbiDigestComparison]) -> Self {
        Self {
            action_abi,
            policy: &[],
        }
    }

    #[must_use]
    pub const fn policy_only(policy: &'a [PolicyDigestComparison]) -> Self {
        Self {
            action_abi: &[],
            policy,
        }
    }

    #[must_use]
    pub const fn action_abi(self) -> &'a [ActionAbiDigestComparison] {
        self.action_abi
    }

    #[must_use]
    pub const fn policy(self) -> &'a [PolicyDigestComparison] {
        self.policy
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DigestVerificationRequest<'a> {
    WorkflowSourceOnly {
        expected_workflow_digest: WorkflowDigest,
    },
    WorkflowAndIr {
        expected_workflow_digest: WorkflowDigest,
        expected_ir_digest: WorkflowDigest,
        found_ir_digest: WorkflowDigest,
    },
    Full {
        expected_workflow_digest: WorkflowDigest,
        expected_ir_digest: WorkflowDigest,
        found_ir_digest: WorkflowDigest,
        evidence: FullDigestEvidence<'a>,
    },
}

impl<'a> DigestVerificationRequest<'a> {
    #[must_use]
    pub const fn workflow_source_only(expected_workflow_digest: WorkflowDigest) -> Self {
        Self::WorkflowSourceOnly {
            expected_workflow_digest,
        }
    }

    #[must_use]
    pub const fn workflow_and_ir(
        expected_workflow_digest: WorkflowDigest,
        expected_ir_digest: WorkflowDigest,
        found_ir_digest: WorkflowDigest,
    ) -> Self {
        Self::WorkflowAndIr {
            expected_workflow_digest,
            expected_ir_digest,
            found_ir_digest,
        }
    }

    #[must_use]
    pub const fn full(
        expected_workflow_digest: WorkflowDigest,
        expected_ir_digest: WorkflowDigest,
        found_ir_digest: WorkflowDigest,
        evidence: FullDigestEvidence<'a>,
    ) -> Self {
        Self::Full {
            expected_workflow_digest,
            expected_ir_digest,
            found_ir_digest,
            evidence,
        }
    }
}
