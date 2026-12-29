const CALLS: [&str; 1] = ["source_store::needs_source"];

#[path = "crates/vb_runtime/src/recovery/full/product.rs"]
mod product {
impl ResumableRecoveryProduct {
    pub(crate) fn materialize_source_store(
        &mut self,
        workflow: &vb_core::CompiledWorkflow,
    ) -> crate::RuntimeResult<()> {
        if !source_store::needs_source(
            self.restored_store.is_some(),
            self.retry_checkpoint.is_some(),
        ) {
            return Ok(());
        }
        let mut store = vb_core::ValueStore::with_max_slots(workflow.resource_contract().max_slots);
        if let Some(metadata) = workflow.source_metadata() {
            vb_core::workflow::source_metadata::seed_source_symbols(metadata, &mut store)?;
        }
        self.restored_store = Some(store.checkpoint_v1());
        Ok(())
    }
}
}

#[path = "crates/vb_runtime/src/runtime/recovery_product.rs"]
mod recovery_product {
impl Runtime {
    fn product_from_evidence(
        &self,
        run: RunId,
        prefix: RecoveryPrefixEvidence,
        rows: RunRows,
        recovered: &RecoveryArtifactWorkflow,
        retained_inputs: crate::recovery::RecoveredRetainedInputs,
        evidence: RecoveredSeedEvidence,
    ) -> RuntimeResult<crate::recovery::RuntimeRecoveryProduct> {
        let (evidence, boundary) =
            Self::recovered_boundary(evidence, &rows, &recovered.workflow)?;
        self.validate_registered_recovery(&recovered.artifact, boundary)?;
        let mut product = Self::product_from_recovered_seed(
            run, prefix, rows, evidence, boundary, retained_inputs,
        )?;
        if let crate::recovery::RuntimeRecoveryProduct::Resumable(resumable) = &mut product {
            resumable.materialize_source_store(&recovered.workflow)?;
        }
        Ok(product)
    }
}
}
