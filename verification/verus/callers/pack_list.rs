const CALLS: [&str; 4] = ["pack_list::populated", "pack_list::ordered", "pack_list::complete", "pack_list::envelope"];
#[path = "crates/vb_storage/src/executor/packed.rs"]
mod packed {
impl ExecutorCatalog {
    pub(crate) fn check_packs(
        &self,
        contracts: &[ActionContract],
        packs: &[ActionPack],
    ) -> Result<(), ExecutorError> {
        if !crate::pack_list::populated(packs.len(), MAX_PACKS)
            || !packs
                .windows(2)
                .all(|pair| matches!(pair, [a, b] if crate::pack_list::ordered(a.action.get(), b.action.get())))
        {
            return Err(ExecutorError::PackMismatch);
        }
        let expected = contracts
            .iter()
            .filter(|contract| contract.side_effect != SideEffect::None)
            .count();
        if !crate::pack_list::complete(packs.len(), expected) {
            return Err(ExecutorError::PackMismatch);
        }
        packs.iter().try_for_each(|pack| {
            let contract = contracts
                .get(usize::from(pack.action.get()))
                .ok_or(ExecutorError::PackMismatch)?;
            self.check_pack(contract, pack)
        })
    }
}
fn checked_envelope(
    artifact: &AcceptedArtifact,
    policy: RuntimePolicy,
) -> Result<&PackedArtifactEvidence, ExecutorError> {
    let ArtifactEvidence::Packed(packed) = &artifact.verification.evidence else {
        return Err(ExecutorError::CatalogRequired);
    };
    if packed.base.schema_version != verification::EVIDENCE_VERSION {
        return Err(crate::JournalError::UnsupportedSchemaVersion {
            version: packed.base.schema_version,
        }
        .into());
    }
    if !crate::pack_list::envelope(
        packed.base.admission_policy == policy,
        packed.packs.len(),
        MAX_PACKS,
        artifact.digest == artifact.verification.digest,
    ) || crate::admission::accepted_artifact_digest(artifact)? != artifact.digest
    {
        return Err(ExecutorError::PackMismatch);
    }
    Ok(packed)
}
}
#[path = "crates/vb_storage/src/executor/packed.rs"]
mod endpoint_verify_artifact {
impl ExecutorCatalog {
    pub fn verify_artifact(
        &self,
        artifact: &AcceptedArtifact,
        policy: RuntimePolicy,
    ) -> Result<CompiledWorkflow, ExecutorError> {
        let packed = checked_envelope(artifact, policy)?;
        let workflow = decode_workflow(artifact)?;
        let expected =
            self.prepare_artifact(&workflow, policy, &artifact.action_contracts, &packed.packs)?;
        verification::verify_expected_bindings(artifact, &expected)?;
        Ok(workflow)
    }
}
}
#[path = "crates/vb_storage/src/executor/packed.rs"]
mod endpoint_pack_for {
impl ExecutorCatalog {
    pub(super) fn pack_for<'a>(
        &self,
        artifact: &'a AcceptedArtifact,
        action: ActionId,
    ) -> Result<&'a ActionPack, ExecutorError> {
        let ArtifactEvidence::Packed(packed) = &artifact.verification.evidence else {
            return Err(ExecutorError::CatalogRequired);
        };
        let index = packed
            .packs
            .binary_search_by_key(&action, |pack| pack.action)
            .map_err(|_| ExecutorError::PackMismatch)?;
        packed.packs.get(index).ok_or(ExecutorError::PackMismatch)
    }
}
}
