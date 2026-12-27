const CALLS: [&str; 3] = ["origin_kernel::after_admission", "origin_kernel::follow", "origin_kernel::complete"];

#[path = "crates/vb_runtime/src/recovery/accounting/origin.rs"]
mod origin {
impl BudgetOriginPrefix {
    fn new(run: vb_core::RunId, budgeted: bool) -> Self {
        Self {
            run,
            budgeted,
            at: origin_kernel::after_admission(),
            origin: None,
        }
    }

    fn accept(&mut self, event: &vb_storage::JournalEvent) -> RuntimeResult<()> {
        let row = match event {
            vb_storage::JournalEvent::CompatibilityDecisionEvent { .. } => PrefixRow::Compatibility,
            vb_storage::JournalEvent::TenantAdmissionEvent { .. } => PrefixRow::Tenant,
            vb_storage::JournalEvent::RunBudgetOriginEvent { started_millis, .. } => {
                self.origin = Some(*started_millis);
                PrefixRow::Origin
            }
            _ => PrefixRow::Work,
        };
        let seq = (event.run_id() == self.run).then(|| event.seq().get());
        self.at = origin_kernel::follow(self.at, row, seq, self.budgeted)
            .ok_or_else(invalid_origin_prefix)?;
        Ok(())
    }

    fn finish(self) -> RuntimeResult<Option<u64>> {
        if !origin_kernel::complete(self.at, self.budgeted) {
            return Err(RuntimeError::RecoveryCannotResume {
                reason: String::from("budget_origin_missing"),
            });
        }
        Ok(self.origin)
    }

}
}
