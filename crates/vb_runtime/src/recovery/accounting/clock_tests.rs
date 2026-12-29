use super::{resolve_run_started_millis, validate_terminal_budget_origin};
use crate::RuntimeError;
use crate::admission::RunAdmission;
use crate::shard::lifecycle::tests::journal_bytes_budget;
use vb_core::{CapabilitySet, RunId, RuntimePolicy, WorkflowDigest};

fn admission(budgeted: bool) -> RunAdmission {
    let digest = WorkflowDigest::from_bytes([7; 32]);
    let run = RunId::new(91);
    let caps = CapabilitySet::empty();
    let policy = RuntimePolicy::Strict;
    if !budgeted {
        return RunAdmission::new(digest, run, caps, policy);
    }
    let mut budget = journal_bytes_budget(4096);
    budget.max_run_time_seconds = 1;
    RunAdmission::with_budget(digest, run, caps, policy, budget)
}

#[test]
fn resolution_preserves_all_recorded_origins_and_requires_budgeted_start() {
    let plain = admission(false);
    let limited = admission(true);
    for record in [None, Some(&plain), Some(&limited)] {
        for time in [0, 1, u64::MAX] {
            assert_eq!(
                resolve_run_started_millis(record, Some(time)),
                Ok(Some(time))
            );
        }
    }
    assert_eq!(resolve_run_started_millis(None, None), Ok(None));
    assert_eq!(resolve_run_started_millis(Some(&plain), None), Ok(None));
    assert_eq!(
        resolve_run_started_millis(Some(&limited), None),
        Err(RuntimeError::RecoveryCannotResume {
            reason: "budget_origin_missing".into(),
        })
    );
}

#[test]
fn terminal_validation_checks_only_paired_deadlines() {
    let limited = admission(true);
    let plain = admission(false);
    for record in [&plain, &limited] {
        assert_eq!(validate_terminal_budget_origin(record, None), Ok(()));
    }
    assert_eq!(
        validate_terminal_budget_origin(&plain, Some(u64::MAX)),
        Ok(())
    );
    assert_eq!(
        validate_terminal_budget_origin(&limited, Some(u64::MAX - 1000)),
        Ok(())
    );
    assert_eq!(
        validate_terminal_budget_origin(&limited, Some(u64::MAX - 999)),
        Err(RuntimeError::RecoveryCannotResume {
            reason: "budget_deadline_invalid".into(),
        })
    );
}
