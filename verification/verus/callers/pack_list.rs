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
