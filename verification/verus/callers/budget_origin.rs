const CALLS: [&str; 3] = ["origin_kernel::after_admission", "origin_kernel::follow", "origin_kernel::complete"];

#[path = "crates/vb_runtime/src/recovery/accounting/origin.rs"]
mod origin {
impl BudgetOriginRows {
    fn started(self, run: RunId, budgeted: bool) -> RuntimeResult<Option<u64>> {
        match self {
            Self::Admitted(rows) if rows.run == run && rows.budgeted == budgeted => rows.finish(),
            _ => Err(invalid_origin_prefix()),
        }
    }

}

impl RowReader for BudgetOriginRows {
    fn push(&mut self, row: &E) {
        *self = match *self {
            Self::Empty => accepted(row),
            Self::Accepted(run) => admitted(run, row),
            Self::Admitted(rows) => rows.accept(row).map_or(Self::Refused, Self::Admitted),
            Self::Refused => Self::Refused,
        };
    }

}

fn admitted(run: RunId, row: &E) -> BudgetOriginRows {
    let budgeted = match row {
        E::RunAdmissionBudget { .. } => true,
        E::RunAdmission { .. } => false,
        _ => return BudgetOriginRows::Refused,
    };
    if row.run_id() != run || row.seq().get() != 1 {
        return BudgetOriginRows::Refused;
    }
    BudgetOriginRows::Admitted(Admitted {
        run,
        budgeted,
        at: origin_kernel::after_admission(),
        origin: None,
    })
}

impl Admitted {
    fn accept(self, event: &E) -> Option<Self> {
        let (row, origin) = match event {
            E::CompatibilityDecisionEvent { .. } => (PrefixRow::Compatibility, self.origin),
            E::TenantAdmissionEvent { .. } => (PrefixRow::Tenant, self.origin),
            E::RunBudgetOriginEvent { started_millis, .. } => {
                (PrefixRow::Origin, Some(*started_millis))
            }
            _ => (PrefixRow::Work, self.origin),
        };
        let seq = (event.run_id() == self.run).then(|| event.seq().get());
        let at = origin_kernel::follow(self.at, row, seq, self.budgeted)?;
        Some(Self { at, origin, ..self })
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

