const CALLS: [&str; 2] = ["admission_kernel::one_more", "admission_kernel::is_sole"];

#[path = "crates/vb_runtime/src/recovery/readers/admission.rs"]
mod admission {
impl AdmissionRows {
    pub(crate) fn current(&self) -> Option<&E> {
        self.row.as_deref().filter(|row| {
            admission_kernel::is_sole(self.admissions)
                && crate::recovery::admission_is_new_bound(row)
        })
    }

}

impl RowReader for AdmissionRows {
    fn push(&mut self, row: &E) {
        match row {
            E::RunAdmission { .. } | E::RunAdmissionBudget { .. } => {
                self.admissions = admission_kernel::one_more(self.admissions);
                if self.row.is_none() {
                    self.row = Some(Box::new(row.clone()));
                }
            }
            E::CompatibilityDecisionEvent { run, decision, .. }
                if decision.boundary == CompatBoundary::IrVersion
                    && self.decisions.iter().all(|(of, _)| of != run) =>
            {
                self.decisions.push((*run, *decision));
            }
            _ => {}
        }
    }

}

}

