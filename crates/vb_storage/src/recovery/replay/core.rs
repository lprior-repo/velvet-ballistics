#![forbid(unsafe_code)]

use super::attempt::run_attempt;
pub use super::attempt::{
    replay_attempt_is_current, replay_attempt_is_stale, replay_attempt_or_default,
    replay_step_order_diverges,
};
use crate::admission::{AcceptedArtifact, accepted_artifact_digest};
use crate::codec::sequence::{self, RowOrder};
use crate::journal::FjallJournal;
use crate::recovery::hydrate_support::{
    verified_action_envelope_digest, verify_action_ticket_event,
};
use crate::recovery::types::{ActionReplayTracker, RecoveryError, RecoveryResult};
use crate::{JournalError, JournalEvent, RunInputBinding};
use vb_core::action::ActionContract;
use vb_core::workflow::{
    CompiledWorkflow, WorkflowParts, plan_step_transition_allowed, try_from_parts_detected,
};
use vb_core::{ActionId, RunId, StepIdx, WorkflowDigest};

mod full;

pub use full::{
    extract_terminal, is_terminal_event, load_snapshot, recover_full_journal,
    recover_snapshot_plus_tail,
};

/// A compiled plan with the action ABI digests its artifact pinned.
pub type RunPlan = (CompiledWorkflow, Box<[(ActionId, WorkflowDigest)]>);

/// How replay judges the order of `StepStarted` rows.
#[derive(Clone, Copy)]
pub enum StepOrder<'a> {
    /// Steps must never move backwards. Valid only for plans without loops.
    Monotonic,
    /// Each transition must be a control edge of the run's compiled plan.
    Plan(&'a CompiledWorkflow),
}

pub fn replay_events(
    events: &[JournalEvent],
    tracker: &mut ActionReplayTracker,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RecoveryResult<Vec<JournalEvent>> {
    replay_events_with_schedule_requirement(events, tracker, true, expected_action_abi_digests)
}

fn replay_events_with_schedule_requirement(
    events: &[JournalEvent],
    tracker: &mut ActionReplayTracker,
    require_schedule: bool,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RecoveryResult<Vec<JournalEvent>> {
    replay_events_in_order(
        events,
        tracker,
        require_schedule,
        StepOrder::Monotonic,
        expected_action_abi_digests,
    )
}

/// Replays a complete run judged against the plan that admitted it.
pub fn replay_events_for_plan(
    events: &[JournalEvent],
    tracker: &mut ActionReplayTracker,
    plan: &CompiledWorkflow,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RecoveryResult<Vec<JournalEvent>> {
    replay_events_in_order(
        events,
        tracker,
        true,
        StepOrder::Plan(plan),
        expected_action_abi_digests,
    )
}

/// Reads one run from the journal and replays it against its accepted
/// artifact. Returns the same events as `recover_full_journal` on a clean run.
/// A run from before plans were stored is judged by `recover_full_journal`.
pub fn recover_run_for_plan(
    journal: &FjallJournal,
    run: RunId,
    tracker: &mut ActionReplayTracker,
) -> RecoveryResult<Vec<JournalEvent>> {
    let events = journal.events_for_run_full(run)?;
    if events.is_empty() {
        return Err(RecoveryError::NoRecoveryData { run });
    }
    if admitted_without_plan(&events) && journal.run_inputs(run)?.is_none() {
        return recover_full_journal(journal, run, tracker, &[], &[]);
    }
    let (plan, digests) = load_run_plan(journal, run)?;
    replay_events_for_plan(&events, tracker, &plan, &digests)
}

/// Older admissions did not bind their inputs, and such a run may have no stored plan.
/// A bound admission always has one, so a missing plan is then a damaged journal.
fn admitted_without_plan(events: &[JournalEvent]) -> bool {
    !events.iter().any(|event| {
        matches!(
            event,
            JournalEvent::RunAdmission {
                input_digest: RunInputBinding::Digest(_),
                ..
            } | JournalEvent::RunAdmissionBudget {
                input_digest: RunInputBinding::Digest(_),
                ..
            }
        )
    })
}

/// Loads the compiled plan and the action ABI digests of a run's accepted
/// artifact. Both come from the artifact, never from the caller.
pub fn load_run_plan(journal: &FjallJournal, run: RunId) -> RecoveryResult<RunPlan> {
    let inputs = journal
        .run_inputs(run)?
        .ok_or(RecoveryError::NoRecoveryData { run })?;
    let record = journal
        .compiled_ir(inputs.artifact_digest())?
        .ok_or(RecoveryError::NoRecoveryData { run })?;
    let artifact: AcceptedArtifact = postcard::from_bytes(&record.ir)
        .map_err(|e| RecoveryError::Journal(JournalError::PostcardDecodeFailed(e)))?;
    let plan = decode_artifact_plan(&artifact)?;
    let digests = action_abi_digests(&artifact.action_contracts)?;
    Ok((plan, digests))
}

/// Integrity of the stored artifact and its plan. Replay reads the plan only;
/// it does not re-admit, so evidence written under an older verifier still
/// yields the plan the run was admitted with.
fn decode_artifact_plan(artifact: &AcceptedArtifact) -> RecoveryResult<CompiledWorkflow> {
    if accepted_artifact_digest(artifact)? != artifact.digest
        || artifact.verification.digest != artifact.digest
    {
        return Err(RecoveryError::Journal(
            JournalError::ArtifactChecksumMismatch,
        ));
    }
    let (parts, trailing) = postcard::take_from_bytes::<WorkflowParts>(&artifact.ir)
        .map_err(|e| RecoveryError::Journal(JournalError::PostcardDecodeFailed(e)))?;
    if !trailing.is_empty() {
        return Err(RecoveryError::Journal(JournalError::ArtifactMalformed));
    }
    let plan = try_from_parts_detected(parts)
        .map_err(|e| RecoveryError::Journal(JournalError::WorkflowReconstruction(e)))?;
    if plan.digest() != artifact.source_digest {
        return Err(RecoveryError::CompiledIrDigestMismatch {
            expected: artifact.source_digest,
            found: plan.digest(),
        });
    }
    Ok(plan)
}

/// Action ABI digests as the runtime computes them: BLAKE3 of the Postcard
/// encoding of each contract.
pub fn action_abi_digests(
    contracts: &[ActionContract],
) -> RecoveryResult<Box<[(ActionId, WorkflowDigest)]>> {
    let mut digests = Vec::new();
    for contract in contracts {
        let bytes =
            postcard::to_allocvec(contract).map_err(|_| RecoveryError::ActionAbiMismatch {
                action_id: contract.id,
            })?;
        digests.push((
            contract.id,
            WorkflowDigest::from_bytes(blake3::hash(&bytes).into()),
        ));
    }
    Ok(digests.into_boxed_slice())
}

fn replay_events_in_order(
    events: &[JournalEvent],
    tracker: &mut ActionReplayTracker,
    require_schedule: bool,
    order: StepOrder<'_>,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RecoveryResult<Vec<JournalEvent>> {
    validate_contiguous_sequences(events)?;
    let max_attempt = run_attempt(events);
    let mut replayed = Vec::new();
    let mut last_step: Option<StepIdx> = None;
    let plan = match order {
        StepOrder::Plan(plan) => Some(plan),
        StepOrder::Monotonic => None,
    };
    for (index, event) in events.iter().enumerate() {
        let (prefix, _) = events.split_at(index);
        tracker.observe_new_invocation(prefix, event, plan);
        if replay_attempt_is_stale(event.attempt(), max_attempt) {
            // A forged restart can raise max_attempt, hiding both schedules
            // from the current-attempt tracker. Check the pair before skipping.
            if let (Some(plan), JournalEvent::ActionScheduledTicket { ticket, .. }) = (plan, event)
                && ticket.attempt > 1
                && plan
                    .node(ticket.step)
                    .and_then(|node| node.retry)
                    .is_some_and(|p| p.delay_ms == 0)
                && let Some(JournalEvent::StepStarted { step, attempt, .. }) = prefix
                    .iter()
                    .rev()
                    .find(|row| !crate::recovery::complete_scalar::keeps_position(row))
                && *step == ticket.step
                && *attempt != ticket.run_attempt
            {
                return Err(RecoveryError::ReplayDivergence {
                    step: ticket.step,
                    detail: "immediate retry differs from restart run attempt".into(),
                });
            }
            replayed.push(event.clone());
            continue;
        }
        last_step = dispatch_replay_event(
            prefix,
            event,
            tracker,
            require_schedule,
            order,
            last_step,
            expected_action_abi_digests,
        )?;
        replayed.push(event.clone());
    }
    Ok(replayed)
}

fn dispatch_replay_event(
    prefix: &[JournalEvent],
    event: &JournalEvent,
    tracker: &mut ActionReplayTracker,
    require_schedule: bool,
    order: StepOrder<'_>,
    last_step: Option<StepIdx>,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RecoveryResult<Option<StepIdx>> {
    match event {
        JournalEvent::StepStarted {
            run, step, attempt, ..
        } => {
            if let (StepOrder::Plan(plan), None, [.., JournalEvent::RetryCheckpoint { .. }]) =
                (order, last_step, prefix)
            {
                return replay_redrive_start(prefix, plan, *run, *attempt, *step);
            }
            replay_step_started_event(*step, last_step, order, prefix, event)
        }
        JournalEvent::ActionCompletedEnvelope { .. } => {
            replay_action_completed_envelope_event(
                event,
                tracker,
                require_schedule,
                expected_action_abi_digests,
            )?;
            Ok(last_step)
        }
        JournalEvent::ActionScheduled { .. }
        | JournalEvent::ActionScheduledTicket { .. }
        | JournalEvent::ActionCompletedEvent { .. }
        | JournalEvent::ActionFailedEvent { .. } => {
            replay_action_event(event, tracker, expected_action_abi_digests)?;
            Ok(last_step)
        }
        _ => Ok(last_step),
    }
}

/// An operator retry starts at the failed step, not at the plan entry.
/// Only the adjacent failure and checkpoint can establish that first edge.
fn replay_redrive_start(
    prefix: &[JournalEvent],
    plan: &CompiledWorkflow,
    run: RunId,
    attempt: u16,
    step: StepIdx,
) -> RecoveryResult<Option<StepIdx>> {
    if let [
        prior @ ..,
        JournalEvent::RunFailedEvent {
            run: failed,
            attempt: previous,
            ..
        },
        JournalEvent::RetryCheckpoint {
            run: owner,
            attempt: next,
            step: target,
            payload_digest,
            payload,
            ..
        },
    ] = prefix
        && *failed == run
        && *owner == run
        && *next == attempt
        && previous.checked_add(1) == Some(attempt)
        && *target == step
        && plan.node(step).is_some()
        && blake3::hash(payload).as_bytes() == payload_digest
        && prior.iter().rev().find_map(|row| match row {
            JournalEvent::StepStarted {
                run, step, attempt, ..
            } => Some((*run, *step, *attempt)),
            _ => None,
        }) == Some((run, step, *previous))
    {
        return Ok(Some(step));
    }
    Err(RecoveryError::ReplayDivergence {
        step,
        detail: "retry start does not match the failed step and checkpoint".to_owned(),
    })
}

fn replay_step_started_event(
    step: StepIdx,
    last_step: Option<StepIdx>,
    order: StepOrder<'_>,
    prefix: &[JournalEvent],
    event: &JournalEvent,
) -> RecoveryResult<Option<StepIdx>> {
    let diverges = match (order, last_step) {
        (StepOrder::Monotonic, None) => false,
        (StepOrder::Plan(plan), None) => step != plan.entry(),
        (StepOrder::Monotonic, Some(_)) => replay_step_order_diverges(last_step, step),
        (StepOrder::Plan(plan), Some(previous)) => {
            !plan_step_transition_allowed(plan, previous, step)
                && !super::fallback::allows(plan, previous, prefix, event)
        }
    };
    if diverges {
        let detail = step_divergence_detail(step, last_step);
        return Err(RecoveryError::ReplayDivergence { step, detail });
    }
    Ok(Some(step))
}

fn step_divergence_detail(step: StepIdx, last_step: Option<StepIdx>) -> String {
    let step_number = step.get();
    match last_step.map(StepIdx::get) {
        None => {
            format!("the history starts at step {step_number}, not at the workflow's first step")
        }
        Some(previous) if step_number < previous => {
            format!("step {step_number} executed before previous step {previous}")
        }
        Some(previous) => {
            format!("step {step_number} is not a control successor of step {previous}")
        }
    }
}

pub(crate) fn check_action_abi_digest_against_expected(
    action_id: ActionId,
    found: WorkflowDigest,
    expected: &[(ActionId, WorkflowDigest)],
) -> RecoveryResult<()> {
    if found == zero_workflow_digest() {
        return Err(RecoveryError::ActionAbiMismatch { action_id });
    }
    for (exp_action_id, exp_digest) in expected {
        if *exp_action_id == action_id {
            if *exp_digest == zero_workflow_digest() || *exp_digest != found {
                return Err(RecoveryError::ActionAbiMismatch {
                    action_id: *exp_action_id,
                });
            }
            return Ok(());
        }
    }
    Err(RecoveryError::ActionAbiMismatch { action_id })
}

const fn zero_workflow_digest() -> WorkflowDigest {
    WorkflowDigest::from_bytes([0; 32])
}
fn replay_action_event(
    event: &JournalEvent,
    tracker: &mut ActionReplayTracker,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RecoveryResult<()> {
    match event {
        JournalEvent::ActionScheduled { action, step, .. } => {
            reject_if_resolved(tracker, *action, *step)
        }
        JournalEvent::ActionScheduledTicket {
            run,
            ticket,
            input,
            output,
            action_abi_digest,
            ..
        } => {
            verify_action_ticket_event(*run, *ticket)?;
            check_action_abi_digest_against_expected(
                ticket.action,
                *action_abi_digest,
                expected_action_abi_digests,
            )?;
            tracker
                .mark_scheduled_ticket_effect(*ticket, *input, *output, *action_abi_digest)
                .map(|_| ())
        }
        JournalEvent::ActionCompletedEvent { action, step, .. } => {
            reject_if_resolved(tracker, *action, *step)?;
            tracker.mark_completed(*action, *step);
            Ok(())
        }
        JournalEvent::ActionFailedEvent { action, step, .. } => {
            reject_if_resolved(tracker, *action, *step)?;
            tracker.mark_failed(*action, *step);
            Ok(())
        }
        _ => Ok(()),
    }
}

fn replay_action_completed_envelope_event(
    event: &JournalEvent,
    tracker: &mut ActionReplayTracker,
    require_schedule: bool,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RecoveryResult<()> {
    let JournalEvent::ActionCompletedEnvelope {
        run,
        ticket,
        output,
        outcome,
        value,
        encoded_len,
        taint,
        value_digest,
        action_abi_digest,
        ..
    } = event
    else {
        return Ok(());
    };
    let verified_digest = verified_action_envelope_digest(
        *run,
        *ticket,
        *outcome,
        value,
        *encoded_len,
        *value_digest,
    )?;
    if require_schedule {
        tracker.require_scheduled_ticket(*ticket, *output, *action_abi_digest)?;
    }
    check_action_abi_digest_against_expected(
        ticket.action,
        *action_abi_digest,
        expected_action_abi_digests,
    )?;
    tracker.mark_completed_envelope(
        *ticket,
        *output,
        *encoded_len,
        *taint,
        verified_digest,
        *action_abi_digest,
    )
}
fn reject_if_resolved(
    tracker: &ActionReplayTracker,
    action: ActionId,
    step: StepIdx,
) -> RecoveryResult<()> {
    if tracker.is_resolved(action, step) {
        return Err(RecoveryError::NonIdempotentActionBlocked { action, step });
    }
    Ok(())
}

fn validate_contiguous_sequences(events: &[JournalEvent]) -> RecoveryResult<()> {
    let Some(first) = events.first() else {
        return Ok(());
    };
    let run = first.run_id();
    let mut expected = first.seq().get();
    for event in events {
        expected = number_behind(run, expected, event).map_err(|detail| {
            RecoveryError::ReplayDivergence {
                step: StepIdx::ZERO,
                detail,
            }
        })?;
    }
    Ok(())
}

/// The number that must stand behind this row, or what is wrong with the row.
fn number_behind(run: RunId, expected: u64, event: &JournalEvent) -> Result<u64, String> {
    let seq = event.seq().get();
    let order = sequence::judge(event.run_id() == run, expected, seq);
    if order == RowOrder::WrongRun {
        return Err(format!(
            "journal run mismatch: expected {run:?}, found {:?}",
            event.run_id()
        ));
    }
    let next = sequence::successor(seq)
        .ok_or_else(|| format!("overflow sentinel sequence {seq} is not valid"))?;
    if order == RowOrder::Gap {
        return Err(format!(
            "journal sequence violation: expected {expected}, found {seq}"
        ));
    }
    Ok(next)
}
