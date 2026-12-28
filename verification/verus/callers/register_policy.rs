const CALLS: [&str; 6] = ["register_policy::shape", "register_policy::contract", "register_policy::identity", "register_policy::evidence", "register_policy::recovery", "register_policy::scoped"];
#[path = "crates/vb_storage/src/executor/catalog.rs"]
mod catalog {
impl ExecutorCatalog {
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
}
