#![forbid(unsafe_code)]

use crate::recovery::types::{
    ActionAbiDigestComparison, DigestVerificationRequest, PolicyDigestComparison, RecoveryError,
    RecoveryFrameSeed, RecoveryFrameSeedProduct, RecoveryHydration, RecoveryResult,
};
use crate::{FjallJournal, JournalEvent};
use vb_core::{ActionId, RunId, StepIdx, WorkflowDigest};

pub fn check_workflow_source_digest(
    journal: &FjallJournal,
    run: RunId,
    expected: WorkflowDigest,
) -> RecoveryResult<()> {
    let events = journal.events_for_run_full(run)?;
    for event in &events {
        if let JournalEvent::RunAccepted { workflow, .. } = event {
            if *workflow != expected {
                return Err(RecoveryError::WorkflowSourceDigestMismatch {
                    expected,
                    found: *workflow,
                });
            }
            return Ok(());
        }
    }
    Err(RecoveryError::NoRecoveryData { run })
}

pub fn check_compiled_ir_digest(
    expected: WorkflowDigest,
    found: WorkflowDigest,
) -> RecoveryResult<()> {
    if expected == found {
        Ok(())
    } else {
        Err(RecoveryError::CompiledIrDigestMismatch { expected, found })
    }
}

pub fn check_action_abi_digest(
    action_id: ActionId,
    expected: WorkflowDigest,
    found: WorkflowDigest,
) -> RecoveryResult<()> {
    if expected == found {
        Ok(())
    } else {
        Err(RecoveryError::ActionAbiMismatch { action_id })
    }
}

pub fn check_policy_digest(
    step: StepIdx,
    expected: WorkflowDigest,
    found: WorkflowDigest,
) -> RecoveryResult<()> {
    if expected == found {
        Ok(())
    } else {
        Err(RecoveryError::PolicyDigestMismatch { step })
    }
}

pub fn verify_digests(
    journal: &FjallJournal,
    run: RunId,
    request: DigestVerificationRequest<'_>,
) -> RecoveryResult<()> {
    match request {
        DigestVerificationRequest::WorkflowSourceOnly {
            expected_workflow_digest,
        } => check_workflow_source_digest(journal, run, expected_workflow_digest),
        DigestVerificationRequest::WorkflowAndIr {
            expected_workflow_digest,
            expected_ir_digest,
            found_ir_digest,
        } => {
            check_workflow_source_digest(journal, run, expected_workflow_digest)?;
            check_compiled_ir_digest(expected_ir_digest, found_ir_digest)
        }
        DigestVerificationRequest::Full {
            expected_workflow_digest,
            expected_ir_digest,
            found_ir_digest,
            evidence,
        } => {
            check_workflow_source_digest(journal, run, expected_workflow_digest)?;
            check_compiled_ir_digest(expected_ir_digest, found_ir_digest)?;
            check_action_abi_comparisons(evidence.action_abi())?;
            check_policy_comparisons(evidence.policy())
        }
    }
}

fn check_action_abi_comparisons(entries: &[ActionAbiDigestComparison]) -> RecoveryResult<()> {
    for entry in entries {
        check_action_abi_digest(entry.action_id, entry.digest.expected, entry.digest.found)?;
    }
    Ok(())
}

fn check_policy_comparisons(entries: &[PolicyDigestComparison]) -> RecoveryResult<()> {
    for entry in entries {
        check_policy_digest(entry.step, entry.digest.expected, entry.digest.found)?;
    }
    Ok(())
}

pub fn check_action_abi_digests(
    entries: &[(ActionId, WorkflowDigest, WorkflowDigest)],
) -> RecoveryResult<()> {
    for (action_id, expected, found) in entries {
        if *expected != *found {
            return Err(RecoveryError::ActionAbiMismatch {
                action_id: *action_id,
            });
        }
    }
    Ok(())
}

pub fn check_policy_digests(
    entries: &[(StepIdx, WorkflowDigest, WorkflowDigest)],
) -> RecoveryResult<()> {
    for (step, expected, found) in entries {
        if *expected != *found {
            return Err(RecoveryError::PolicyDigestMismatch { step: *step });
        }
    }
    Ok(())
}

pub fn recover_runtime_summary(
    journal: &FjallJournal,
    run: RunId,
) -> RecoveryResult<RecoveryHydration> {
    let events = journal.events_for_run_full(run)?;
    if events.is_empty() {
        return Err(RecoveryError::NoRecoveryData { run });
    }
    crate::recovery::replay::summary::summarize_recovery_events(&events)
}

pub fn recover_runtime_summary_with_expected(
    journal: &FjallJournal,
    run: RunId,
    expected: crate::recovery::types::RecoveryTerminalState,
) -> RecoveryResult<RecoveryHydration> {
    let events = journal.events_for_run_full(run)?;
    if events.is_empty() {
        return Err(RecoveryError::NoRecoveryData { run });
    }
    let hydration = crate::recovery::replay::summary::summarize_recovery_events(&events)?;

    let found_str = terminal_state_to_string(hydration.summary().terminal);
    let expected_str = terminal_state_to_string(Some(expected));

    if found_str != expected_str {
        return Err(RecoveryError::TerminalStateMismatch {
            expected: expected_str,
            found: found_str,
        });
    }

    Ok(hydration)
}

fn terminal_state_to_string(
    terminal: Option<crate::recovery::types::RecoveryTerminalState>,
) -> String {
    match terminal {
        None => "NoTerminal".to_owned(),
        Some(crate::recovery::types::RecoveryTerminalState::Cancelled) => "Cancelled".to_owned(),
        Some(crate::recovery::types::RecoveryTerminalState::Killed) => "Killed".to_owned(),
        Some(crate::recovery::types::RecoveryTerminalState::Failed) => "Failed".to_owned(),
        Some(crate::recovery::types::RecoveryTerminalState::Finished { .. }) => {
            "Finished".to_owned()
        }
    }
}

pub fn recover_runtime_frame_seed(
    journal: &FjallJournal,
    run: RunId,
) -> RecoveryResult<RecoveryFrameSeedProduct> {
    recover_raw_runtime_frame_seed(journal, run).map(RecoveryFrameSeedProduct::from_seed)
}

pub fn recover_raw_runtime_frame_seed(
    journal: &FjallJournal,
    run: RunId,
) -> RecoveryResult<RecoveryFrameSeed> {
    let events = journal.events_for_run_full(run)?;
    if events.is_empty() {
        return Err(RecoveryError::NoRecoveryData { run });
    }
    crate::recovery::replay::summary::recover_raw_runtime_frame_seed_from_events(&events)
}

pub fn recover_run_admission(
    journal: &FjallJournal,
    run: RunId,
) -> RecoveryResult<Option<crate::recovery::types::RecoveredRunAdmission>> {
    let events = journal.events_for_run_full(run)?;
    if events.is_empty() {
        return Err(RecoveryError::NoRecoveryData { run });
    }
    Ok(crate::recovery::replay::summary::recover_run_admission_from_events(&events))
}

pub fn recover_all_incomplete_runs(
    journal: &FjallJournal,
) -> RecoveryResult<Vec<RecoveryHydration>> {
    let headers = journal.run_headers()?;
    let mut recovered = Vec::new();

    for header in headers {
        let events = journal.events_for_run_full(header.run)?;
        if events.is_empty() {
            return Err(RecoveryError::NoRecoveryData { run: header.run });
        }
        if crate::recovery::replay::core::extract_terminal(&events).is_none() {
            recovered.push(crate::recovery::replay::summary::summarize_recovery_events(
                &events,
            )?);
        }
    }

    Ok(recovered)
}
