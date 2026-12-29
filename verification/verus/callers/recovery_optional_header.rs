const CALLS: [&str; 2] = ["prefix_guard::optional", "prefix_guard::origin"];

#[path = "crates/vb_storage/src/recovery/complete_scalar/driver/events/admission.rs"]
mod admission {
impl Driver<'_> {
    pub(super) fn apply_admission_event(&mut self, event: &E) -> RecoveryResult<()> {
        if let Some(result) = self.apply_admission_header(event) {
            return result;
        }
        if let Some(result) = self.apply_origin_prefix_event(event) {
            return result;
        }
        match event {
            E::RunContinuation { .. } if self.accepted && self.admitted && !self.started => Ok(()),
            E::PolicyDecisionEvent { .. }
            | E::GateOpenedEvent { .. }
            | E::GateDecisionEvent { .. }
            | E::GateOpenedBoundEvent { .. }
            | E::GateDecisionBoundEvent { .. }
                if self.accepted =>
            {
                Ok(())
            }
            _ => Err(self.unsupported_event(event)),
        }
    }

    fn apply_origin_prefix_event(&mut self, event: &E) -> Option<RecoveryResult<()>> {
        match event {
            E::CompatibilityDecisionEvent { seq, .. } => {
                Some(self.accept_optional_admission(seq.get(), true, event))
            }
            E::TenantAdmissionEvent { seq, .. } => {
                Some(self.accept_optional_admission(seq.get(), false, event))
            }
            E::RunBudgetOriginEvent { seq, .. } => {
                Some(self.accept_budget_origin(seq.get(), event))
            }
            _ => None,
        }
    }

    fn accept_optional_admission(
        &mut self,
        seq: u64,
        compatibility: bool,
        event: &E,
    ) -> RecoveryResult<()> {
        if !self.valid_optional_admission(seq, compatibility) {
            return Err(self.unsupported_event(event));
        }
        if compatibility {
            self.compatibility_seen = true;
        } else {
            self.tenant_seen = true;
        }
        self.advance_admission_seq()
    }

    fn accept_budget_origin(&mut self, seq: u64, event: &E) -> RecoveryResult<()> {
        if !self.valid_budget_origin(seq) {
            return Err(self.unsupported_event(event));
        }
        self.origin_seen = true;
        self.advance_admission_seq()
    }

    fn prefix(&self) -> prefix_guard::Prefix {
        prefix_guard::Prefix {
            accepted: self.accepted,
            admitted: self.admitted,
            closed: self.admission_prefix_closed,
            origin: self.origin_seen,
            next: self.next_admission_seq,
            compatibility: self.compatibility_seen,
            tenant: self.tenant_seen,
            budgeted: self.budgeted_admission,
        }
    }

    fn valid_optional_admission(&self, seq: u64, compatibility: bool) -> bool {
        prefix_guard::optional(self.prefix(), seq, compatibility)
    }

    fn valid_budget_origin(&self, seq: u64) -> bool {
        prefix_guard::origin(self.prefix(), seq)
    }

    fn advance_admission_seq(&mut self) -> RecoveryResult<()> {
        self.next_admission_seq = self
            .next_admission_seq
            .checked_add(1)
            .ok_or_else(|| invalid(self.frame.pc(), "admission sequence overflow"))?;
        Ok(())
    }
}
}
