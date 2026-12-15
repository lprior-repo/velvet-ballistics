mod retry_generation;
pub use retry_generation::{
    RetryPlanningAttachment, RetryPlanningError, RetryPolicyRecord, decode_retry_planning,
    encode_retry_planning,
};

use crate::{CompileErrors, check_idempotency_gates, compile_workflow_with_contracts};
use vb_core::budget::WholeWorkflowBudget;
use vb_core::{ActionContract, CompiledWorkflow, WorkflowDigest, WorkflowError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompilationBinding {
    Workflow,
    Payload,
    ActionContracts,
    ResourcePolicy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompilerCheck {
    WorkflowReconstruction,
    SharedIrGatesWithContracts,
    IdempotencyDeclarations,
    ActionRegistry,
    CanonicalWorkflowDigest,
    WholeWorkflowBudget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceProvenance {
    CompiledIrOnly,
    CompiledSourceSpec(WorkflowDigest),
}

#[derive(Debug, thiserror::Error)]
pub enum ArtifactVerificationError {
    #[error("source compilation failed: {0}")]
    Compilation(#[from] CompileErrors),
    #[error("compiled workflow validation failed: {0}")]
    Workflow(#[from] WorkflowError),
    #[error("compiled IR gate failed: {0}")]
    Validation(#[from] vb_validate::ValidationError),
    #[error("action registry invalid: {0}")]
    ActionRegistry(#[from] vb_core::action::ActionRegistryError),
    #[error("artifact evidence encoding failed: {0}")]
    Encoding(#[from] postcard::Error),
    #[error("{binding:?} digest mismatch: claimed {claimed:?}, computed {computed:?}")]
    DigestMismatch {
        binding: CompilationBinding,
        claimed: WorkflowDigest,
        computed: WorkflowDigest,
    },
}

#[derive(Debug, Clone)]
pub struct VerifiedCompilation {
    workflow: CompiledWorkflow,
    payload: Box<[u8]>,
    contracts: Box<[ActionContract]>,
    source: SourceProvenance,
    payload_digest: WorkflowDigest,
    contract_digest: WorkflowDigest,
    policy_digest: WorkflowDigest,
    budget: WholeWorkflowBudget,
}

impl VerifiedCompilation {
    #[must_use]
    pub const fn workflow(&self) -> &CompiledWorkflow {
        &self.workflow
    }

    #[must_use]
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }

    #[must_use]
    pub fn contracts(&self) -> &[ActionContract] {
        &self.contracts
    }

    #[must_use]
    pub const fn source_provenance(&self) -> SourceProvenance {
        self.source
    }

    #[must_use]
    pub const fn payload_digest(&self) -> WorkflowDigest {
        self.payload_digest
    }

    #[must_use]
    pub const fn action_contract_digest(&self) -> WorkflowDigest {
        self.contract_digest
    }

    #[must_use]
    pub const fn policy_digest(&self) -> WorkflowDigest {
        self.policy_digest
    }

    #[must_use]
    pub const fn budget(&self) -> &WholeWorkflowBudget {
        &self.budget
    }

    #[must_use]
    pub const fn checks(&self) -> [CompilerCheck; 6] {
        [
            CompilerCheck::WorkflowReconstruction,
            CompilerCheck::SharedIrGatesWithContracts,
            CompilerCheck::IdempotencyDeclarations,
            CompilerCheck::ActionRegistry,
            CompilerCheck::CanonicalWorkflowDigest,
            CompilerCheck::WholeWorkflowBudget,
        ]
    }
}

pub fn compile_verified_artifact(
    source: &[u8],
    contracts: &[ActionContract],
) -> Result<VerifiedCompilation, ArtifactVerificationError> {
    let workflow = compile_workflow_with_contracts(source, contracts)?;
    let mut candidate = verify_compiled_artifact(&workflow, contracts)?;
    candidate.source = SourceProvenance::CompiledSourceSpec(digest(source));
    Ok(candidate)
}

pub fn verify_compiled_artifact(
    workflow: &CompiledWorkflow,
    contracts: &[ActionContract],
) -> Result<VerifiedCompilation, ArtifactVerificationError> {
    let mut parts = workflow.to_parts();
    let workflow = crate::mod_compile_lowering::checked_workflow(parts.clone())?;
    vb_validate::shared::validate_with_contracts(&parts, contracts)?;
    vb_core::action::validate_action_registry(contracts)?;
    check_idempotency_gates(contracts)?;
    let payload = postcard::to_allocvec(&parts)?.into_boxed_slice();
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    check_digest(
        CompilationBinding::Workflow,
        workflow.digest(),
        &postcard::to_allocvec(&parts)?,
    )?;
    let budget = WholeWorkflowBudget::compute(&parts.nodes, parts.entry, &parts.resource_contract)?;
    Ok(VerifiedCompilation {
        workflow,
        payload_digest: digest(&payload),
        payload,
        contracts: contracts.to_vec().into_boxed_slice(),
        source: SourceProvenance::CompiledIrOnly,
        contract_digest: digest(&postcard::to_allocvec(contracts)?),
        policy_digest: digest(&postcard::to_allocvec(&parts.resource_contract)?),
        budget,
    })
}

fn digest(bytes: &[u8]) -> WorkflowDigest {
    WorkflowDigest::from_bytes(blake3::hash(bytes).into())
}

fn check_digest(
    binding: CompilationBinding,
    claimed: WorkflowDigest,
    bytes: &[u8],
) -> Result<(), ArtifactVerificationError> {
    let computed = digest(bytes);
    if claimed != computed {
        return Err(ArtifactVerificationError::DigestMismatch {
            binding,
            claimed,
            computed,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{SourceProvenance, compile_verified_artifact, verify_compiled_artifact};
    use vb_core::workflow::WorkflowIrProfile;

    const CONCURRENT_SOURCE: &str = "\
version: velvet-ballistics/v1
name: concurrent_artifact
when: {manual: {}}
inputs:
  items: {is: list, of: any, max: 4}
steps:
  - id: seed
    set: {output: base, value: '42'}
  - id: outer
    for_each:
      input: '$input.items'
      variable: entry
      at_once: 2
      steps:
        - id: leaf
          set: {output: picked, value: '$entry'}
  - id: done
    finish: {result: '$base'}
";

    #[test]
    fn compile_and_verify_artifact_accept_concurrent_v3_workflow() -> Result<(), String> {
        let compiled = compile_verified_artifact(CONCURRENT_SOURCE.as_bytes(), &[])
            .map_err(|err| format!("compile_verified_artifact failed: {err}"))?;
        check_assert_eq!(
            compiled.workflow().ir_profile(),
            WorkflowIrProfile::ConcurrentV3
        );
        check_condition!(matches!(
            compiled.source_provenance(),
            SourceProvenance::CompiledSourceSpec(_)
        ));

        let rechecked = verify_compiled_artifact(compiled.workflow(), &[])
            .map_err(|err| format!("verify_compiled_artifact failed: {err}"))?;
        check_assert_eq!(
            rechecked.workflow().ir_profile(),
            WorkflowIrProfile::ConcurrentV3
        );
        check_assert_eq!(
            rechecked.source_provenance(),
            SourceProvenance::CompiledIrOnly
        );
        check_assert_eq!(rechecked.payload_digest(), compiled.payload_digest());
        Ok(())
    }
}
