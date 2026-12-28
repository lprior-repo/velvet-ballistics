#![forbid(unsafe_code)]

use super::origin_kernel::{self, Prefix, PrefixRow};
use crate::recovery::readers::{RowReader, read};
use crate::{RuntimeError, RuntimeResult};
use serde::{Deserialize, Serialize};
use vb_core::RunId;
use vb_storage::JournalEvent as E;

#[must_use]
#[cfg(test)]
pub(crate) fn hydrate_run_budget_origin(events: &[E]) -> Option<u64> {
    let run = events.first()?.run_id();
    let budgeted = matches!(events.get(1), Some(E::RunAdmissionBudget { .. }));
    read(BudgetOriginRows::default(), events)
        .started(run, budgeted)
        .ok()
        .flatten()
}

pub(crate) fn recover_run_budget_origin(
    events: &[E],
    run: RunId,
    admission: &crate::admission::RunAdmission,
) -> RuntimeResult<Option<u64>> {
    read(BudgetOriginRows::default(), events).recover(run, admission)
}

/// The rows in front of the work of a run, up to the moment its budget started.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum BudgetOriginRows {
    #[default]
    Empty,
    Accepted(RunId),
    Admitted(Admitted),
    Refused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Admitted {
    run: RunId,
    budgeted: bool,
    at: Prefix,
    origin: Option<u64>,
}

impl BudgetOriginRows {
    pub(crate) fn recover(
        self,
        run: RunId,
        admission: &crate::admission::RunAdmission,
    ) -> RuntimeResult<Option<u64>> {
        let found = self.started(run, admission.budget().is_some())?;
        resolve_run_started_millis(Some(admission), found)
    }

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

fn accepted(row: &E) -> BudgetOriginRows {
    match row {
        E::RunAccepted { run, seq, .. } if seq.get() == 0 => BudgetOriginRows::Accepted(*run),
        _ => BudgetOriginRows::Refused,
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

fn invalid_origin_prefix() -> RuntimeError {
    RuntimeError::RecoveryCannotResume {
        reason: String::from("budget_origin_invalid"),
    }
}

pub(crate) fn resolve_run_started_millis(
    admission: Option<&crate::admission::RunAdmission>,
    recovered: Option<u64>,
) -> RuntimeResult<Option<u64>> {
    let budgeted = admission.is_some_and(|admission| admission.budget().is_some());
    match (recovered, budgeted) {
        (Some(started), _) => Ok(Some(started)),
        (None, true) => Err(RuntimeError::RecoveryCannotResume {
            reason: String::from("budget_origin_missing"),
        }),
        (None, false) => Ok(None),
    }
}
