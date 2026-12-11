use super::super::replay_events;
use crate::recovery::types::{ActionReplayTracker, RecoveryError, RecoveryResult};
use crate::{FjallJournal, JournalEvent};
use vb_core::{ActionId, RunId, StepIdx, WorkflowDigest};

/// Replays a full journal for a run when no snapshot is available.
/// Returns the ordered sequence of journal events and populates the action tracker.
///
/// ## GAP-3: Policy Digest Verification
///
/// When `expected_policy_digests` is non-empty, the journal must contain a
/// `RunAdmission` or `RunAdmissionBudget` event with a non-zero
/// `RunPolicyPin::Pinned` digest matching every expected entry; otherwise
/// `PolicyDigestMismatch` is returned for the failing step.
/// vb-xk9y9: Action ABI digest verification. When expected_action_abi_digests
/// is non-empty, the journal must contain at least one ActionScheduled event,
/// otherwise the action ABI digests cannot be verified and we return
/// ActionAbiMismatch for the first expected action. This is the symmetric
/// contract to GAP-3 (policy digest verification).
pub fn recover_full_journal(
    journal: &FjallJournal,
    run: RunId,
    tracker: &mut ActionReplayTracker,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
    expected_policy_digests: &[(StepIdx, WorkflowDigest)],
) -> RecoveryResult<Vec<JournalEvent>> {
    let events = journal.events_for_run_full(run)?;
    if events.is_empty() {
        return Err(RecoveryError::NoRecoveryData { run });
    }

    verify_expected_policy_digests(&events, expected_policy_digests)?;

    let missing_required_action_schedule = !expected_action_abi_digests.is_empty()
        && !events.iter().any(|e| {
            matches!(
                e,
                JournalEvent::ActionScheduled { .. } | JournalEvent::ActionScheduledTicket { .. }
            )
        });
    if missing_required_action_schedule
        && let Some((action_id, _)) = expected_action_abi_digests.first()
    {
        return Err(RecoveryError::ActionAbiMismatch {
            action_id: *action_id,
        });
    }

    replay_events(&events, tracker, expected_action_abi_digests)
}

/// Verifies `expected_policy_digests` against the latest admitted policy pin
/// recorded in `events`.
///
/// When `expected_policy_digests` is empty, no policy verification is requested
/// and this returns `Ok(())`. Otherwise, the journal must contain a
/// `RunAdmission` or `RunAdmissionBudget` event with a non-zero
/// `RunPolicyPin::Pinned(found)` digest that matches every non-zero expected
/// digest; otherwise `RecoveryError::PolicyDigestMismatch { step }` is returned
/// for the failing (or first expected) step.
pub(super) fn verify_expected_policy_digests(
    events: &[JournalEvent],
    expected_policy_digests: &[(StepIdx, WorkflowDigest)],
) -> RecoveryResult<()> {
    let Some((first_step, _)) = expected_policy_digests.first() else {
        return Ok(());
    };

    let latest_policy_pin = events.iter().rev().find_map(|event| match event {
        JournalEvent::RunAdmission { policy_pin, .. }
        | JournalEvent::RunAdmissionBudget { policy_pin, .. } => Some(*policy_pin),
        _ => None,
    });

    let Some(crate::RunPolicyPin::Pinned(found)) = latest_policy_pin else {
        return Err(RecoveryError::PolicyDigestMismatch { step: *first_step });
    };

    let zero = super::super::zero_workflow_digest();
    if found == zero {
        return Err(RecoveryError::PolicyDigestMismatch { step: *first_step });
    }

    for (step, expected) in expected_policy_digests {
        if *expected == zero || *expected != found {
            return Err(RecoveryError::PolicyDigestMismatch { step: *step });
        }
    }

    Ok(())
}
