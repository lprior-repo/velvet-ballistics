impl Shard {
    fn restore_recovered_quota(
        &mut self,
        run: vb_core::RunId,
        state: &mut crate::shard::RunState,
        recovered_tenant: Option<vb_core::ids::TenantId>,
    ) -> RuntimeResult<()> {
        if let Some(tenant) = recovered_tenant {
            attach_recovered_tenant(state, tenant);
        }
        self.reserve_run_budget(run, state.admission.as_ref(), &state.workflow)
    }
}

fn attach_recovered_tenant(state: &mut crate::shard::RunState, tenant: vb_core::ids::TenantId) {
    let Some(admission) = state.admission.take() else {
        return;
    };
    state.admission = Some(if admission.tenant().is_none() {
        admission.with_tenant(tenant)
    } else {
        admission
    });
}
