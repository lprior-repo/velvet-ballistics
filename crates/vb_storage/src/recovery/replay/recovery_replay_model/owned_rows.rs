use super::{Check, Key, action_id, run_id};
use crate::recovery::replay::owned_for_each_summary::{pending_actions, summary};
use crate::recovery::types::{RecoveredPendingAction, RecoveryRuntimeSummary};
use crate::{EventSeq, JournalEvent};
use vb_core::StepIdx;

// The seed counts physical rows, even when ReplayNext classifies a duplicate
// and leaves the logical effects unchanged. Only accepted prefixes reach here.
fn expected_summary(journal: &str) -> Check<RecoveryRuntimeSummary> {
    let count = |code| u64::try_from(journal.matches(code).count()).map_err(|e| e.to_string());
    let scheduled = count('S')?;
    let completed = count('A')?;
    let resolved = completed
        .checked_add(count('F')?)
        .ok_or("resolution count")?;
    let rows = scheduled.checked_add(resolved).ok_or("row count")?;
    Ok(RecoveryRuntimeSummary {
        run: run_id(),
        first_seq: EventSeq::ZERO,
        last_seq: EventSeq::new(rows.checked_sub(1).ok_or("empty prefix")?),
        workflow: None,
        steps_started: 0,
        steps_succeeded: completed,
        actions_scheduled: scheduled,
        actions_resolved: resolved,
        suspensions: 0,
        slots_written: completed,
        terminal: None,
    })
}

// The TLC projection retains scheduled keys after completion. Only scheduled
// keys whose resolution is still Open belong in a recovered pending queue.
fn expected_pending(state: &str) -> Vec<RecoveredPendingAction> {
    Key::ALL
        .into_iter()
        .zip(state.as_bytes().chunks_exact(2))
        .filter(|(_, flags)| *flags == b"1O")
        .map(|(key, _)| RecoveredPendingAction {
            step: StepIdx::new(key.slots().2),
            action: action_id(),
        })
        .collect()
}

pub(super) fn check(journal: &str, state: &str, replayed: &[JournalEvent]) -> Check<()> {
    let expected = (expected_summary(journal)?, expected_pending(state));
    let actual = (summary(replayed), pending_actions(replayed));
    if actual != expected {
        return Err(format!(
            "{journal} {state}: owned rows {actual:?} != {expected:?}"
        ));
    }
    Ok(())
}
