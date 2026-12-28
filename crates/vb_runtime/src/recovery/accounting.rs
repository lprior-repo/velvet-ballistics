use crate::{RuntimeError, RuntimeResult};

#[path = "accounting/origin.rs"]
mod origin;
#[path = "accounting/origin_kernel.rs"]
mod origin_kernel;

#[cfg(test)]
pub(crate) use origin::hydrate_run_budget_origin;
pub(crate) use origin::{recover_run_budget_origin, resolve_run_started_millis};

/// The attempt that the last call of each step had reached. Its ticket sets the count, because
/// a new call can start below the one before it; any other row of the call only raises it.
#[must_use]
pub(crate) fn recover_action_attempts(
    events: &[vb_storage::JournalEvent],
    step_count: u16,
) -> Box<[u16]> {
    let mut attempts = crate::shard::helpers::new_action_attempts(step_count);
    for event in events {
        let (step, attempt, ceiling) = match event {
            vb_storage::JournalEvent::ActionScheduledTicket { ticket, .. } => {
                (ticket.step, ticket.attempt, ticket.attempt)
            }
            vb_storage::JournalEvent::ActionScheduled { step, attempt, .. }
            | vb_storage::JournalEvent::ActionCompletedEvent { step, attempt, .. }
            | vb_storage::JournalEvent::ActionFailedEvent { step, attempt, .. } => {
                (*step, *attempt, u16::MAX)
            }
            vb_storage::JournalEvent::ActionCompletedEnvelope { ticket, .. }
            | vb_storage::JournalEvent::ActionAbandoned { ticket, .. } => {
                (ticket.step, ticket.attempt, u16::MAX)
            }
            _ => continue,
        };
        if let Some(slot) = attempts.get_mut(step.as_usize()) {
            *slot = attempt.max((*slot).min(ceiling));
        }
    }
    attempts
}

#[must_use]
pub(crate) fn hydrate_run_tenant(
    events: &[vb_storage::JournalEvent],
) -> Option<vb_core::ids::TenantId> {
    events.iter().rev().find_map(|event| match event {
        vb_storage::JournalEvent::TenantAdmissionEvent { tenant, .. } => Some(*tenant),
        _ => None,
    })
}

pub(crate) fn recover_journal_bytes_written(
    events: &[vb_storage::JournalEvent],
) -> RuntimeResult<u64> {
    let mut total = 0u64;
    for event in events {
        let len = crate::journal::storage_event_bytes(event)?;
        total = total.checked_add(len).ok_or(RuntimeError::EncodeFailed)?;
    }
    Ok(total)
}

pub(crate) fn recover_admission_accounting(
    admission: Option<&crate::admission::RunAdmission>,
    action_attempts: Option<Box<[u16]>>,
    journal_bytes_written: Option<u64>,
    step_count: u16,
) -> RuntimeResult<(Box<[u16]>, u64)> {
    let budgeted = admission.is_some_and(|value| value.budget().is_some());
    let action_attempts = match (action_attempts, budgeted) {
        (Some(attempts), _) => {
            if attempts.len() != usize::from(step_count) {
                return Err(missing_accounting("action_attempts_length_mismatch"));
            }
            attempts
        }
        (None, true) => return Err(missing_accounting("action_attempts_missing")),
        (None, false) => crate::shard::helpers::new_action_attempts(step_count),
    };
    let journal_bytes_written = match (journal_bytes_written, budgeted) {
        (Some(bytes), _) => bytes,
        (None, true) => return Err(missing_accounting("journal_bytes_missing")),
        (None, false) => 0,
    };
    Ok((action_attempts, journal_bytes_written))
}

fn missing_accounting(reason: &'static str) -> RuntimeError {
    RuntimeError::RecoveryCannotResume {
        reason: String::from(reason),
    }
}

/// A start later than the clock means that the clock went back. The run has then
/// used no time that this clock can see, and it keeps its deadline.
pub(crate) fn validate_lifetime_budget(
    budget: Option<&vb_core::AggregateResourceBudget>,
    started: u64,
    now: u64,
) -> RuntimeResult<()> {
    let Some(budget) = budget else {
        return Ok(());
    };
    recovery_lifetime(started, budget)?
        .check(now)
        .map_err(|_| RuntimeError::RecoveryCannotResume {
            reason: String::from("run_lifetime_expired"),
        })
}

fn recovery_lifetime(
    started: u64,
    budget: &vb_core::AggregateResourceBudget,
) -> RuntimeResult<vb_core::budget::RunLifetimeBudget> {
    vb_core::budget::RunLifetimeBudget::from_budget(started, budget).map_err(|_| {
        RuntimeError::RecoveryCannotResume {
            reason: String::from("budget_deadline_invalid"),
        }
    })
}

pub(crate) fn validate_terminal_budget_origin(
    admission: &crate::admission::RunAdmission,
    origin: Option<u64>,
) -> RuntimeResult<()> {
    if let (Some(started), Some(budget)) = (origin, admission.budget()) {
        let _lifetime = recovery_lifetime(started, &budget)?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) fn validate_recovered_lifetime(
    admission: Option<&crate::admission::RunAdmission>,
    recovered: Option<u64>,
    now: u64,
) -> RuntimeResult<Option<u64>> {
    let Some(started) = resolve_run_started_millis(admission, recovered)? else {
        return Ok(None);
    };
    let budget = admission.and_then(crate::admission::RunAdmission::budget);
    validate_lifetime_budget(budget.as_ref(), started, now)?;
    Ok(Some(started))
}
pub(crate) fn validate_recovered_lifetime_at_wall_clock(
    admission: Option<&crate::admission::RunAdmission>,
    recovered: Option<u64>,
) -> RuntimeResult<Option<u64>> {
    let Some(started) = resolve_run_started_millis(admission, recovered)? else {
        return Ok(None);
    };
    let budget = admission.and_then(crate::admission::RunAdmission::budget);
    validate_lifetime_budget(budget.as_ref(), started, recovery_wall_clock()?)?;
    Ok(Some(started))
}

fn recovery_wall_clock() -> RuntimeResult<u64> {
    crate::shard::helpers::wall_clock_millis_since_epoch().ok_or(
        RuntimeError::RecoveryCannotResume {
            reason: String::from("wall_clock_unavailable"),
        },
    )
}

/// Highest action fencing token journaled for a run. Zero when none is recorded.
pub(crate) fn recover_highest_fencing_token(events: &[vb_storage::JournalEvent]) -> u64 {
    events
        .iter()
        .filter_map(|event| match event {
            vb_storage::JournalEvent::ActionScheduledTicket { ticket, .. }
            | vb_storage::JournalEvent::ActionCompletedEnvelope { ticket, .. }
            | vb_storage::JournalEvent::ActionAbandoned { ticket, .. } => {
                Some(ticket.fencing_token)
            }
            _ => None,
        })
        .fold(0, u64::max)
}
