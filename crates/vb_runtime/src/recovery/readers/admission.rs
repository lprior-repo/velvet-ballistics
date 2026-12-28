#![forbid(unsafe_code)]

use super::RowReader;
use serde::{Deserialize, Serialize};
use vb_core::ids::RunId;
use vb_storage::JournalEvent as E;
use vb_storage::compat::{CompatBoundary, CompatDecision};

#[path = "admission_kernel.rs"]
mod admission_kernel;
use admission_kernel::Admissions;

/// The admission of a run and what was decided about the version of its artifact.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AdmissionRows {
    admissions: Admissions,
    /// The first admission row.
    row: Option<Box<E>>,
    /// The first decision about the artifact version for each run that has one.
    decisions: Vec<(RunId, CompatDecision)>,
}

impl AdmissionRows {
    /// The one admission row of the run, if it binds its input and its policy.
    pub(crate) fn current(&self) -> Option<&E> {
        self.row.as_deref().filter(|row| {
            admission_kernel::is_sole(self.admissions)
                && crate::recovery::admission_is_new_bound(row)
        })
    }

    pub(crate) fn admission(&self) -> Option<crate::admission::RunAdmission> {
        let admission = crate::recovery::budgeted_admission(self.current()?)?;
        let run = admission.run_id();
        let decision = self.decisions.iter().find(|(of, _)| *of == run);
        Some(match decision {
            Some((_, decision)) => admission.with_ir_compat_decision(*decision),
            None => admission,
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
