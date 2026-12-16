impl Runtime {
    /// Admits a resolved submission on its owning shard without driving any steps.
    /// Returns backpressure if the shard has earlier queued work. The next tick
    /// drives the admitted frame. Journal durability follows the configured port.
    pub fn admit_compiled_submission(
        &mut self,
        run: RunId,
        workflow: CompiledWorkflow,
        inputs: &[(SlotIdx, SlotValue)],
        caps: CapabilitySet,
        contracts: &[ActionContract],
    ) -> RuntimeResult<()> {
        self.shard_for_mut(run)?
            .admit_compiled_submission(run, workflow, inputs, caps, contracts)
    }

    /// Makes an admitted run's journal prefix durable before acknowledging it to
    /// an external submitter. Volatile runtimes have no prefix to flush to disk.
    pub fn persist_admitted_run(&self, run: RunId) -> RuntimeResult<()> {
        self.journal.flush_run_prefix(run)?;
        if let Some(journal) = self.journal.storage_journal() {
            journal.persist_strict()?;
        }
        Ok(())
    }

    pub fn submit_direct(&self, run: RunId, workflow: CompiledWorkflow) -> RuntimeResult<()> {
        self.submit_direct_with_grants(run, workflow, CapabilitySet::empty())
    }

    pub fn submit_direct_with_grants(
        &self,
        run: RunId,
        workflow: CompiledWorkflow,
        caps: CapabilitySet,
    ) -> RuntimeResult<()> {
        let shard = self.shard_for(run)?;
        shard.validate_submit_admission(run, &workflow, caps.clone())?;
        shard.enqueue(ShardCommand::Submit {
            run,
            workflow,
            caps,
        })
    }

    pub fn submit_direct_with_lifetime_cap(
        &self,
        run: RunId,
        workflow: CompiledWorkflow,
        caps: CapabilitySet,
        max_run_time_seconds: std::num::NonZeroU64,
    ) -> RuntimeResult<()> {
        let shard = self.shard_for(run)?;
        let profile_cap = vb_core::BoundednessPolicy::DEFAULT.absolute_max_run_time_seconds;
        let requested_cap = max_run_time_seconds.get();
        if requested_cap > profile_cap {
            return Err(RuntimeError::AdmissionArtifactInvalid {
                digest: workflow.digest(),
            });
        }
        shard.validate_submit_admission(run, &workflow, caps.clone())?;
        shard.enqueue(ShardCommand::SubmitWithLifetimeCap {
            run,
            workflow,
            caps,
            max_run_time_seconds,
        })
    }

    pub fn submit_direct_with_tenant(
        &self,
        run: RunId,
        workflow: CompiledWorkflow,
        caps: CapabilitySet,
        tenant: vb_core::ids::TenantId,
    ) -> RuntimeResult<()> {
        let shard = self.shard_for(run)?;
        shard.validate_submit_admission(run, &workflow, caps.clone())?;
        shard.enqueue(ShardCommand::SubmitTenantScoped {
            run,
            workflow,
            caps,
            tenant,
        })
    }

    pub fn submit_direct_with_tenant_and_contracts(
        &self,
        run: RunId,
        workflow: CompiledWorkflow,
        caps: CapabilitySet,
        action_contracts: Box<[ActionContract]>,
        tenant: vb_core::ids::TenantId,
    ) -> RuntimeResult<()> {
        self.submit_direct_with_tenant_inputs_grants_and_contracts(
            run,
            workflow,
            Box::default(),
            caps,
            action_contracts,
            tenant,
        )
    }

    pub fn submit_direct_with_tenant_inputs_grants_and_contracts(
        &self,
        run: RunId,
        workflow: CompiledWorkflow,
        inputs: Box<[(SlotIdx, SlotValue)]>,
        caps: CapabilitySet,
        action_contracts: Box<[ActionContract]>,
        tenant: vb_core::ids::TenantId,
    ) -> RuntimeResult<()> {
        let shard = self.shard_for(run)?;
        shard.validate_submit_admission_with_contracts(
            run,
            &workflow,
            caps.clone(),
            &action_contracts,
        )?;
        shard.enqueue(ShardCommand::SubmitTenantWithInputsAndContracts {
            run,
            workflow,
            inputs,
            caps,
            action_contracts,
            tenant,
        })
    }

    pub fn submit_direct_with_grants_and_contracts(
        &self,
        run: RunId,
        workflow: CompiledWorkflow,
        caps: CapabilitySet,
        action_contracts: Box<[ActionContract]>,
    ) -> RuntimeResult<()> {
        let shard = self.shard_for(run)?;
        shard.validate_submit_admission_with_contracts(
            run,
            &workflow,
            caps.clone(),
            &action_contracts,
        )?;
        shard.enqueue(ShardCommand::SubmitWithContracts {
            run,
            workflow,
            caps,
            action_contracts,
        })
    }

    pub fn submit_direct_with_inputs_grants_and_contracts(
        &self,
        run: RunId,
        workflow: CompiledWorkflow,
        inputs: Box<[(SlotIdx, SlotValue)]>,
        caps: CapabilitySet,
        action_contracts: Box<[ActionContract]>,
    ) -> RuntimeResult<()> {
        let shard = self.shard_for(run)?;
        shard.validate_submit_admission_with_contracts(
            run,
            &workflow,
            caps.clone(),
            &action_contracts,
        )?;
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow,
            inputs,
            caps,
            action_contracts,
        })
    }

    pub fn submit_compiled(&self, run: RunId, workflow: CompiledWorkflow) -> RuntimeResult<()> {
        self.submit_direct(run, workflow)
    }

    pub fn submit_compiled_with_grants(
        &self,
        run: RunId,
        workflow: CompiledWorkflow,
        caps: CapabilitySet,
    ) -> RuntimeResult<()> {
        self.submit_direct_with_grants(run, workflow, caps)
    }

    pub fn submit_compiled_with_inputs(
        &self,
        run: RunId,
        workflow: CompiledWorkflow,
        inputs: Box<[(SlotIdx, SlotValue)]>,
    ) -> RuntimeResult<()> {
        self.submit_compiled_with_inputs_and_grants(run, workflow, inputs, CapabilitySet::empty())
    }

    pub fn submit_compiled_with_inputs_and_grants(
        &self,
        run: RunId,
        workflow: CompiledWorkflow,
        inputs: Box<[(SlotIdx, SlotValue)]>,
        caps: CapabilitySet,
    ) -> RuntimeResult<()> {
        let shard = self.shard_for(run)?;
        shard.validate_submit_admission(run, &workflow, caps.clone())?;
        shard.enqueue(ShardCommand::SubmitWithInputs {
            run,
            workflow,
            inputs,
            caps,
        })
    }
}
