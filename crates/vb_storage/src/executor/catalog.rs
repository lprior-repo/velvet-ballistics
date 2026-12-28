use super::receipt::hash;
use super::{ExecutedConformance, ExecutorError, RegisterGrant};
use vb_core::action_pack::{
    ActionPack, ActionPackDigest, CapabilityScopeSpec, ExecutorIdentity, ExecutorVersionDigest,
    IdempotencyClass, ManifestDigest, ReceiptSchemaDigest, RecoveryClass, TimeoutPolicy,
};
use vb_core::{ActionContract, ActionId, ActionTicket, Idempotency, RetrySafety, SideEffect};

#[derive(Debug, Clone)]
pub struct ExecutorCatalog {
    checked: ExecutedConformance,
}

impl ExecutorCatalog {
    pub fn run_registered_conformance() -> Result<Self, ExecutorError> {
        Ok(Self {
            checked: super::conformance::execute_suite()?,
        })
    }

    pub fn conformance(&self) -> &ExecutedConformance {
        &self.checked
    }

    pub fn register_pack(
        &self,
        contract: &ActionContract,
        scope: CapabilityScopeSpec,
        recovery: RecoveryClass,
    ) -> Result<ActionPack, ExecutorError> {
        let pack = ActionPack {
            action: contract.id,
            manifest: ManifestDigest::from_digest(hash(&postcard::to_allocvec(contract)?)),
            executor: ExecutorIdentity::FjallRegisterV1,
            executor_version: version(),
            scope,
            receipt_schema: receipt_schema(),
            timeout: TimeoutPolicy {
                timeout_ms: contract.timeout_ms,
            },
            idempotency: IdempotencyClass::KeyEnforcedByExecutor,
            recovery,
            duplicate_ticket_test: self.checked.digest(),
        };
        self.check_pack(contract, &pack)?;
        Ok(pack)
    }

    pub(super) fn check_pack(
        &self,
        contract: &ActionContract,
        pack: &ActionPack,
    ) -> Result<(), ExecutorError> {
        check_contract(contract)?;
        use crate::register_policy;
        if !register_policy::identity(
            pack.action == contract.id,
            pack.executor == ExecutorIdentity::FjallRegisterV1,
            pack.executor_version == version(),
            pack.receipt_schema == receipt_schema(),
        ) || !register_policy::evidence(
            pack.manifest == ManifestDigest::from_digest(hash(&postcard::to_allocvec(contract)?)),
            pack.duplicate_ticket_test == self.checked.digest(),
            pack.timeout.timeout_ms == contract.timeout_ms,
            pack.idempotency == IdempotencyClass::KeyEnforcedByExecutor,
            register_policy::recovery(
                pack.recovery == RecoveryClass::Blocked,
                pack.recovery == RecoveryClass::ReconcileReceipt,
                false,
            ),
        ) {
            return Err(ExecutorError::PackMismatch);
        }
        Ok(())
    }

    pub fn issue_register_grant(
        &self,
        artifact: &crate::AcceptedArtifact,
        ticket: ActionTicket,
        scope: CapabilityScopeSpec,
    ) -> Result<RegisterGrant, ExecutorError> {
        self.verify_artifact(artifact, vb_core::RuntimePolicy::Strict)?;
        let pack = self.pack_for(artifact, ticket.action)?;
        if !crate::register_policy::scoped(
            pack.scope.namespace,
            pack.scope.key,
            scope.namespace,
            scope.key,
        ) {
            return Err(ExecutorError::Unauthorized);
        }
        let grant = RegisterGrant {
            artifact: artifact.digest,
            pack: pack_digest(pack)?,
            ticket,
            scope,
            timeout_ms: pack.timeout.timeout_ms,
        };
        grant.validate(ticket)?;
        Ok(grant)
    }
    pub fn validate_receipt(
        &self,
        artifact: &crate::AcceptedArtifact,
        ticket: ActionTicket,
        value: i64,
        receipt: &super::RegisterReceipt,
    ) -> Result<(), ExecutorError> {
        let pack = self.pack_for(artifact, ticket.action)?;
        let grant = self.issue_register_grant(artifact, ticket, pack.scope)?;
        let expected = super::receipt::record(&grant, value, receipt.effect_ordinal())?;
        super::receipt::validate_record(&receipt.0)?;
        if receipt.0 != expected {
            return Err(ExecutorError::ReceiptConflict);
        }
        Ok(())
    }

    pub fn issue_scoped_grant(
        &self,
        artifact: &crate::AcceptedArtifact,
        register: &RegisterGrant,
        params: vb_core::ScopedGrantParams,
    ) -> Result<vb_core::ScopedGrant, ExecutorError> {
        self.validate_scoped_grant_request(artifact, register, &params)?;
        Ok(vb_core::ScopedGrant::issue(
            params,
            artifact.digest,
            register.ticket,
        )?)
    }

    pub fn issue_scoped_grant_for_bound_gate(
        &self,
        artifact: &crate::AcceptedArtifact,
        register: &RegisterGrant,
        params: vb_core::ScopedGrantParams,
        approval: &vb_core::manual_gate::BoundApprovalReceipt,
    ) -> Result<vb_core::ScopedGrant, ExecutorError> {
        self.validate_scoped_grant_request(artifact, register, &params)?;
        Ok(vb_core::ScopedGrant::issue_for_bound_gate(
            params,
            artifact.digest,
            register.ticket,
            approval,
        )?)
    }

    fn validate_scoped_grant_request(
        &self,
        artifact: &crate::AcceptedArtifact,
        register: &RegisterGrant,
        params: &vb_core::ScopedGrantParams,
    ) -> Result<(), ExecutorError> {
        self.verify_artifact(artifact, vb_core::RuntimePolicy::Strict)?;
        register.validate(register.ticket)?;
        if register.artifact_digest() != artifact.digest || params.scope != register.scope {
            return Err(ExecutorError::Unauthorized);
        }
        let pack = self.pack_for(artifact, register.ticket.action)?;
        if pack_digest(pack)? != register.pack {
            return Err(ExecutorError::Unauthorized);
        }
        let contract = artifact
            .action_contracts
            .iter()
            .find(|contract| contract.id == register.ticket.action)
            .ok_or(ExecutorError::PackMismatch)?;
        if pack.scope != params.scope
            || contract.required_capabilities.as_ref() != [params.capability.clone()]
        {
            return Err(ExecutorError::Unauthorized);
        }
        Ok(())
    }

    pub fn declared_scope(
        &self,
        artifact: &crate::AcceptedArtifact,
        action: ActionId,
    ) -> Result<CapabilityScopeSpec, ExecutorError> {
        Ok(self.pack_for(artifact, action)?.scope)
    }

    pub fn require_receipt_recovery(
        &self,
        artifact: &crate::AcceptedArtifact,
        action: vb_core::ActionId,
    ) -> Result<(), ExecutorError> {
        self.verify_artifact(artifact, vb_core::RuntimePolicy::Strict)?;
        let class = self.pack_for(artifact, action)?.recovery;
        if !crate::register_policy::recovery(
            class == RecoveryClass::Blocked,
            class == RecoveryClass::ReconcileReceipt,
            true,
        ) {
            return Err(ExecutorError::PackMismatch);
        }
        Ok(())
    }
}

fn check_contract(contract: &ActionContract) -> Result<(), ExecutorError> {
    let cap = vb_core::Capability::new("velvet.register.write".into(), contract.id);
    let sized = crate::register_policy::shape(
        contract.input_slot_count,
        contract.output_slot_count,
        contract.max_input_bytes,
        contract.max_output_bytes,
        contract.timeout_ms,
    );
    if !crate::register_policy::contract(
        contract.side_effect == SideEffect::Writes,
        contract.idempotency == Idempotency::IdempotentExternal,
        contract.retry_safety == RetrySafety::KeyRequired,
        contract.required_capabilities.as_ref() == [cap],
        sized,
    ) {
        return Err(ExecutorError::PackMismatch);
    }
    Ok(())
}

pub(super) fn pack_digest(pack: &ActionPack) -> Result<ActionPackDigest, ExecutorError> {
    Ok(ActionPackDigest::from_digest(hash(&postcard::to_allocvec(
        pack,
    )?)))
}

pub(super) fn receipt_schema() -> ReceiptSchemaDigest {
    ReceiptSchemaDigest::from_digest(hash(include_bytes!("receipt.rs")))
}

pub(super) fn version() -> ExecutorVersionDigest {
    let mut hasher = blake3::Hasher::new();
    [
        include_bytes!("register.rs").as_slice(),
        include_bytes!("receipt.rs").as_slice(),
        include_bytes!("authority.rs").as_slice(),
        include_bytes!("conformance.rs").as_slice(),
        include_bytes!("catalog.rs").as_slice(),
    ]
    .iter()
    .for_each(|source| {
        hasher.update(source);
    });
    ExecutorVersionDigest::from_digest(vb_core::WorkflowDigest::from_bytes(
        hasher.finalize().into(),
    ))
}
