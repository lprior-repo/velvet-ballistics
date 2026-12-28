use vb_core::budget::{
    AggregateBudgetError, AggregateReservation, AggregateResourceCapacity, ShardUsageSnapshot,
};
use vb_core::ids::TenantId;

use crate::shard::types::PendingQuotaReservation;

fn aggregate_accounting_error(error: AggregateBudgetError) -> RuntimeError {
    match error {
        AggregateBudgetError::CapacityExceeded {
            resource,
            requested,
            available,
        } => RuntimeError::ResourceQuotaExceeded {
            resource,
            requested,
            available,
        },
        // The sum exceeded the counter's representable range. No u64 can
        // report the requested total in ResourceQuotaExceeded.
        AggregateBudgetError::Overflow { resource } => vb_core::errors::CoreError::BudgetExceeded {
            budget: resource,
            limit: u64::MAX,
        }
        .into(),
        AggregateBudgetError::Underflow { resource } => {
            RuntimeError::ResourceAccountingUnderflow { resource }
        }
        _ => RuntimeError::ResourceAccountingUnderflow {
            resource: "aggregate_usage",
        },
    }
}

impl crate::shard::Shard {
    pub(crate) fn pending_submission_quota(
        &self,
        command: &crate::shard::ShardCommand,
    ) -> RuntimeResult<Option<PendingQuotaReservation>> {
        match command {
            crate::shard::ShardCommand::Submit { workflow, .. }
            | crate::shard::ShardCommand::SubmitWithLifetimeCap { workflow, .. }
            | crate::shard::ShardCommand::SubmitPrePersisted { workflow, .. }
            | crate::shard::ShardCommand::SubmitWithInputs { workflow, .. }
            | crate::shard::ShardCommand::SubmitWithContracts { workflow, .. }
            | crate::shard::ShardCommand::SubmitWithInputsAndContracts { workflow, .. } => {
                Self::workflow_quota(None, workflow)
            }
            crate::shard::ShardCommand::SubmitTenantScoped {
                workflow, tenant, ..
            }
            | crate::shard::ShardCommand::SubmitTenantWithInputsAndContracts {
                workflow,
                tenant,
                ..
            } => Self::workflow_quota(Some(*tenant), workflow),
            crate::shard::ShardCommand::Recover { command } => Ok(Self::recovered_quota(command)),
            _ => Ok(None),
        }
    }

    fn workflow_quota(
        tenant: Option<TenantId>,
        workflow: &vb_core::workflow::CompiledWorkflow,
    ) -> RuntimeResult<Option<PendingQuotaReservation>> {
        let budget =
            vb_core::budget::AggregateResourceBudget::from_workflow(workflow).map_err(|_| {
                RuntimeError::AdmissionArtifactInvalid {
                    digest: workflow.digest(),
                }
            })?;
        Ok(Some(PendingQuotaReservation {
            tenant,
            cost_units: budget.max_cost_units,
        }))
    }

    /// A recovered run is charged what its record says, not what `with_loop_tickets` lets it
    /// issue: a run or its neighbours that fitted their quota before a restart must fit after it.
    fn recovered_quota(
        command: &crate::shard::types::RecoverRunCommand,
    ) -> Option<PendingQuotaReservation> {
        let crate::shard::types::RecoveredAdmissionKind::Historical(admission) = &command.admission
        else {
            return None;
        };
        let budget = admission.budget()?;
        Some(PendingQuotaReservation {
            tenant: admission.tenant().or(command.recovered_tenant),
            cost_units: budget.max_cost_units,
        })
    }

    /// Configure the shared ledger's per-tenant and global cost limits.
    pub fn set_resource_quotas(
        &mut self,
        tenant_quota_cost_units: u64,
        global_quota_cost_units: u64,
    ) {
        self.quota
            .set_limits_unchecked(tenant_quota_cost_units, global_quota_cost_units);
    }

    /// Aggregate usage is local to this shard. Tenant charges are shared by
    /// the shards using the same quota ledger and include queued reservations.
    #[must_use]
    pub fn usage_snapshot(&self) -> ShardUsageSnapshot {
        let mut snapshot = self.quota.usage().tenants().clone();
        snapshot.aggregate = self.ledger.active_usage;
        snapshot
    }

    #[must_use]
    pub fn global_cost_usage(&self) -> u64 {
        self.quota.global_usage()
    }

    /// Limit the sum of this shard's admitted budgets. Every active run must
    /// have a reservation, including runs temporarily checked out for execution.
    /// Both max_cost_units and global_quota_cost_units cap the shard's cost sum.
    /// The tenant_quota_cost_units field is not applied here. Use
    /// [Self::set_resource_quotas] for shared tenant and global cost limits.
    pub fn set_aggregate_capacity(
        &mut self,
        capacity: AggregateResourceCapacity,
    ) -> RuntimeResult<()> {
        let active = self.runs.keys().chain(self.checked_out_run_iter());
        for run in active {
            if !self.ledger.reservations.contains_key(run) {
                return Err(RuntimeError::UnsupportedOperation {
                    operation: "aggregate_budget_required",
                });
            }
        }
        self.ledger
            .active_usage
            .fits_within(&capacity)
            .map_err(aggregate_accounting_error)?;
        self.ledger.aggregate_capacity = Some(capacity);
        Ok(())
    }

    fn checked_usage_after(
        &self,
        requested: &vb_core::AggregateResourceBudget,
    ) -> RuntimeResult<vb_core::AggregateResourceUsage> {
        let next = self
            .ledger
            .active_usage
            .try_add_budget(requested)
            .map_err(aggregate_accounting_error)?;
        if let Some(capacity) = &self.ledger.aggregate_capacity {
            next.fits_within(capacity)
                .map_err(aggregate_accounting_error)?;
        }
        Ok(next)
    }

    pub(crate) fn reserve_run_budget(
        &mut self,
        run: vb_core::RunId,
        admission: Option<&crate::admission::RunAdmission>,
        workflow: &vb_core::workflow::CompiledWorkflow,
    ) -> RuntimeResult<()> {
        let bytes = crate::shard::value_reservation::reserved_bytes(workflow);
        let total = self.ledger.values.admit(run, bytes)?;
        self.ledger.values.reserve_slot()?;
        self.reserve_aggregate_budget(run, admission)?;
        self.ledger.values.charge(run, bytes, total);
        Ok(())
    }

    fn handle_missing_budget(&self) -> RuntimeResult<()> {
        if !super::super::handle_missing_budget_kernel::handle_missing_budget(
            self.ledger.aggregate_capacity.is_some(),
        ) {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "aggregate_budget_required",
            });
        }
        Ok(())
    }

    fn reserve_aggregate_budget(
        &mut self,
        run: vb_core::RunId,
        admission: Option<&crate::admission::RunAdmission>,
    ) -> RuntimeResult<()> {
        let Some((tenant, requested)) =
            admission.and_then(|record| record.budget().map(|budget| (record.tenant(), budget)))
        else {
            return self.handle_missing_budget();
        };
        if self.ledger.reservations.contains_key(&run) || self.charged_quotas.contains_key(&run) {
            return Err(RuntimeError::RunAlreadyExists);
        }
        let next = self.checked_usage_after(&requested)?;
        // Finish all fallible preparation before claiming an already queued charge
        // or reserving a new one. The caller rolls back unclaimed queued charges.
        Self::reserve_index_map_slot(&mut self.ledger.reservations, run, self.max_active_runs)?;
        Self::reserve_index_map_slot(&mut self.charged_quotas, run, self.max_active_runs)?;
        self.reserve_admission_quota(run, tenant, requested.max_cost_units)?;
        self.ledger
            .reservations
            .insert(run, AggregateReservation { run, requested });
        self.ledger.active_usage = next;
        Ok(())
    }

    pub(crate) fn reserve_admission_quota(
        &mut self,
        run: vb_core::RunId,
        tenant: Option<TenantId>,
        cost_units: u64,
    ) -> RuntimeResult<()> {
        if let Some((reserved_run, reservation)) = self.ledger.pending_quota_reservation
            && reserved_run == run
        {
            if reservation.tenant != tenant || reservation.cost_units != cost_units {
                return Err(RuntimeError::ResourceAccountingUnderflow {
                    resource: "pending_quota_reservation_mismatch",
                });
            }
            self.ledger.pending_quota_reservation = None;
            self.charged_quotas.insert(run, (tenant, cost_units));
            return Ok(());
        }
        if self.charged_quotas.contains_key(&run) {
            return Err(RuntimeError::RunAlreadyExists);
        }
        self.quota.reserve(tenant, cost_units)?;
        self.charged_quotas.insert(run, (tenant, cost_units));
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn charge_admission_quota(
        &mut self,
        run: vb_core::RunId,
        tenant: Option<TenantId>,
        cost_units: u64,
    ) -> RuntimeResult<()> {
        self.reserve_admission_quota(run, tenant, cost_units)
    }

    pub(crate) fn release_admission_quota(&mut self, run: vb_core::RunId) -> RuntimeResult<()> {
        self.ledger.values.release(run)?;
        let Some(&(tenant, cost_units)) = self.charged_quotas.get(&run) else {
            if self.ledger.reservations.contains_key(&run) {
                return Err(RuntimeError::ResourceAccountingUnderflow {
                    resource: "missing_cost_charge",
                });
            }
            return Ok(());
        };
        let next = match self.ledger.reservations.get(&run) {
            Some(reservation) => self
                .ledger
                .active_usage
                .try_subtract_budget(&reservation.requested)
                .map_err(aggregate_accounting_error)?,
            None => self.ledger.active_usage,
        };
        self.quota.release(tenant, cost_units)?;
        let _removed = self.charged_quotas.swap_remove(&run);
        let _reservation = self.ledger.reservations.swap_remove(&run);
        self.ledger.active_usage = next;
        Ok(())
    }

    pub(crate) fn release_state_quota(&mut self, run: vb_core::RunId) -> RuntimeResult<()> {
        self.release_admission_quota(run)
    }

    pub(crate) fn release_all_admission_quotas(&mut self) -> RuntimeResult<()> {
        let runs: Vec<vb_core::RunId> = self.charged_quotas.keys().copied().collect();
        for run in runs {
            self.release_admission_quota(run)?;
        }
        self.ledger.values.release_all();
        Ok(())
    }
}
