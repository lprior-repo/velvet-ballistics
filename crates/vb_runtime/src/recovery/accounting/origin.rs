#![forbid(unsafe_code)]

use super::origin_kernel::{self, Prefix, PrefixRow};
use crate::{RuntimeError, RuntimeResult};

#[must_use]
#[cfg(test)]
pub(crate) fn hydrate_run_budget_origin(events: &[vb_storage::JournalEvent]) -> Option<u64> {
    let run = events.first()?.run_id();
    let budgeted = matches!(
        events.get(1),
        Some(vb_storage::JournalEvent::RunAdmissionBudget { .. })
    );
    parse_budget_origin_prefix(events, run, budgeted)
        .ok()
        .flatten()
}

pub(crate) fn recover_run_budget_origin(
    events: &[vb_storage::JournalEvent],
    run: vb_core::RunId,
    admission: &crate::admission::RunAdmission,
) -> RuntimeResult<Option<u64>> {
    let budgeted = admission.budget().is_some();
    let found = parse_budget_origin_prefix(events, run, budgeted)?;
    resolve_run_started_millis(Some(admission), found)
}

fn parse_budget_origin_prefix(
    events: &[vb_storage::JournalEvent],
    run: vb_core::RunId,
    budgeted: bool,
) -> RuntimeResult<Option<u64>> {
    validate_origin_header(events, run, budgeted)?;
    let mut prefix = BudgetOriginPrefix::new(run, budgeted);
    events
        .iter()
        .skip(2)
        .try_for_each(|event| prefix.accept(event))?;
    prefix.finish()
}

fn validate_origin_header(
    events: &[vb_storage::JournalEvent],
    run: vb_core::RunId,
    budgeted: bool,
) -> RuntimeResult<()> {
    let accepted = events.first().ok_or_else(invalid_origin_prefix)?;
    let admission = events.get(1).ok_or_else(invalid_origin_prefix)?;
    if !matches!(accepted, vb_storage::JournalEvent::RunAccepted { run: found, seq, .. }
        if *found == run && seq.get() == 0)
    {
        return Err(invalid_origin_prefix());
    }
    let valid_admission = match admission {
        vb_storage::JournalEvent::RunAdmissionBudget {
            run: found, seq, ..
        } => *found == run && seq.get() == 1 && budgeted,
        vb_storage::JournalEvent::RunAdmission {
            run: found, seq, ..
        } => *found == run && seq.get() == 1 && !budgeted,
        _ => false,
    };
    if valid_admission {
        Ok(())
    } else {
        Err(invalid_origin_prefix())
    }
}

struct BudgetOriginPrefix {
    run: vb_core::RunId,
    budgeted: bool,
    at: Prefix,
    origin: Option<u64>,
}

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
