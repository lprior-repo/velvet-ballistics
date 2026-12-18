#![forbid(unsafe_code)]

use super::super::support::{TestResult, run_finished};
use super::case::{
    OwnedCase, RUN, action_output, action_step, output_for, pending_action, retry_timer,
    wait_for_retry,
};
use vb_core::action::{ActionFailure, ActionFailureCode};
use vb_core::{ActionTicket, SlotValue, Taint};
use vb_runtime::{RuntimeError, run_checkpoint::RunCheckpointV1, runtime::Runtime};
use vb_storage::{FjallJournal, JournalEvent};
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

const SOURCE: &str = "version: velvet-ballistics/v1
name: nested_repeat_retry_charge
when: {manual: {}}
inputs: {seed: {is: number, min: 0, max: 100}}
steps:
  - id: outer
    repeat:
      max_attempts: 2
      steps:
        - id: inner
          repeat:
            max_attempts: 2
            steps:
              - id: work
                try_again: {max_attempts: 2, delay: '25ms'}
                do: {action: '0', input: '$input.seed'}
  - id: done
    finish: {result: '$step.outer'}
";

const DRIVE_BOUND: usize = 64;
const INVOCATIONS: [u64; 4] = [2, 5, 12, 15];
const RETRY_CHARGE: u64 = 15;
const FINAL_CHARGE: u64 = 23;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
enum Cut {
    Timer,
    Issued,
}

#[derive(serde::Deserialize)]
struct ModelDecision {
    cut: Cut,
    proposal: u64,
    accepted: bool,
    charge: u64,
}

#[derive(serde::Deserialize)]
struct ModelOracle {
    tickets: Vec<(u64, u16)>,
    final_charge: u64,
    cuts: Vec<ModelDecision>,
}

impl ModelOracle {
    fn load() -> TestResult<Self> {
        Ok(serde_json::from_str(include_str!(
            "../../fixtures/nested_repeat_retry.json"
        ))?)
    }

    fn decision(&self, cut: Cut, proposal: u64) -> TestResult<&ModelDecision> {
        let mut matches = self
            .cuts
            .iter()
            .filter(|row| row.cut == cut && row.proposal == proposal);
        let decision = matches.next().ok_or("proposal missing from TLC fixture")?;
        ensure!(matches.next().is_none())?;
        Ok(decision)
    }
}

#[test]
fn repeat_inside_repeat_retry_restores_exact_charge_at_both_cuts() -> TestResult {
    let oracle = ModelOracle::load()?;
    let cold = OwnedCase::new_from_source(RUN, SOURCE)?;
    let reference = OwnedCase::new_from_source(RUN, SOURCE)?;
    let (journal, mut runtime) = cold.activate()?;
    let (reference_journal, mut reference_runtime) = reference.activate()?;
    let failed = drive_to_retry_timer(&cold, &journal, &mut runtime)?;
    let reference_failed =
        drive_to_retry_timer(&reference, &reference_journal, &mut reference_runtime)?;
    try_assert_eq!(failed, reference_failed)?;
    let prefix = journal.events_for_run_full(RUN)?;
    let timer = retry_timer(&prefix, failed)?;
    let reference_timer = retry_timer(
        &reference_journal.events_for_run_full(RUN)?,
        reference_failed,
    )?;
    drop(runtime);
    drop(journal);

    let (journal, mut runtime) = cold.recover()?;
    try_assert_eq!(journal.events_for_run_full(RUN)?, prefix)?;
    compare_installed_state(
        &runtime,
        &reference_runtime,
        oracle.decision(Cut::Timer, RETRY_CHARGE)?,
    )?;
    let step = action_step(&cold)?;
    let reissued = wait_for_retry(&mut runtime, &journal, &cold, step, &timer)?;
    let reference_reissued = wait_for_retry(
        &mut reference_runtime,
        &reference_journal,
        &reference,
        step,
        &reference_timer,
    )?;
    try_assert_eq!(reissued, reference_reissued)?;
    let issued_prefix = journal.events_for_run_full(RUN)?;
    drop(runtime);
    drop(journal);

    let (journal, mut runtime) = cold.recover()?;
    try_assert_eq!(journal.events_for_run_full(RUN)?, issued_prefix)?;
    compare_installed_state(
        &runtime,
        &reference_runtime,
        oracle.decision(Cut::Issued, RETRY_CHARGE)?,
    )?;
    try_assert_eq!(
        runtime.lookup_pending_action_ticket(RUN, u64::from(step.get())),
        Some(reissued)
    )?;
    finish(&cold, &journal, &mut runtime, reissued, &oracle)?;
    finish(
        &reference,
        &reference_journal,
        &mut reference_runtime,
        reference_reissued,
        &oracle,
    )?;
    try_assert_eq!(
        journal.events_for_run_full(RUN)?.get(prefix.len()..),
        reference_journal
            .events_for_run_full(RUN)?
            .get(prefix.len()..)
    )?;
    Ok(())
}

#[test]
fn repeat_inside_repeat_retry_refuses_rehashed_wrong_charge_without_mutation() -> TestResult {
    let oracle = ModelOracle::load()?;
    for cut in [Cut::Timer, Cut::Issued] {
        let case = OwnedCase::new_from_source(RUN, SOURCE)?;
        let (journal, mut runtime) = case.activate()?;
        let failed = drive_to_retry_timer(&case, &journal, &mut runtime)?;
        let prefix = journal.events_for_run_full(RUN)?;
        let timer = retry_timer(&prefix, failed)?;
        let checkpoint: RunCheckpointV1 = postcard::from_bytes(&timer.checkpoint)?;
        try_assert_eq!(checkpoint.frame.executed, RETRY_CHARGE)?;
        let mut event = prefix.last().cloned().ok_or("retry timer missing")?;
        if cut == Cut::Issued {
            wait_for_retry(&mut runtime, &journal, &case, action_step(&case)?, &timer)?;
        }
        drop(runtime);
        drop(journal);
        for wrong_charge in [RETRY_CHARGE - 1, RETRY_CHARGE + 1] {
            let decision = oracle.decision(cut, wrong_charge)?;
            try_assert_eq!(decision.charge, RETRY_CHARGE)?;
            replace_timer_charge(&case, &mut event, wrong_charge)?;
            assert_retry_refused(&case, &event, decision)?;
        }
    }
    Ok(())
}

fn assert_retry_refused(
    case: &OwnedCase,
    event: &JournalEvent,
    decision: &ModelDecision,
) -> TestResult {
    let (journal, mut runtime) = case.open()?;
    let before = journal.events_for_run_full(RUN)?;
    try_assert_eq!(
        before.iter().find(|row| row.seq() == event.seq()),
        Some(event)
    )?;
    let pending = runtime.pending_boundary_snapshot(8);
    let counters = runtime.counters_snapshot();
    let result = runtime.recover_and_resume(RUN);
    try_assert_eq!(result.is_ok(), decision.accepted)?;
    try_assert_eq!(
        result,
        Err(RuntimeError::RecoveryCannotResume {
            reason: String::from("execution_accounting_unproven"),
        })
    )?;
    runtime.tick_all()?;
    try_assert_eq!(runtime.pending_boundary_snapshot(8), pending)?;
    try_assert_eq!(runtime.counters_snapshot(), counters)?;
    ensure!(matches!(
        runtime.inspect_run_state(RUN),
        Err(RuntimeError::RunNotFound)
    ))?;
    try_assert_eq!(journal.events_for_run_full(RUN)?, before)?;
    Ok(())
}

#[test]
fn repeat_recovery_requires_a_new_start_and_owned_backedge() -> TestResult {
    use vb_storage::recovery::{
        RecoveryError, replay::summary::derive::recover_checkpoint_prefix_summary,
    };
    let case = OwnedCase::new_from_source(RUN, SOURCE)?;
    let (journal, mut runtime) = case.activate()?;
    drive_to_retry_timer(&case, &journal, &mut runtime)?;
    let events = journal.events_for_run_full(RUN)?;
    let second = events.iter().position(|e| matches!(e, JournalEvent::ActionScheduledTicket {ticket,..} if ticket.seq.get() == 5)).ok_or("second schedule missing")?;
    let valid = events.get(..=second).ok_or("missing repeated schedule")?;
    let first = valid
        .iter()
        .position(|e| matches!(e, JournalEvent::ActionCompletedEnvelope { .. }))
        .ok_or("missing completion")?;
    let start = second.checked_sub(1).ok_or("no new start")?;
    let step = action_step(&case)?;
    let action = vb_core::ActionId::new(0);
    try_assert_eq!(
        recover_checkpoint_prefix_summary(valid, &case.workflow)?.actions_scheduled,
        2
    )?;
    for invalid in [0, 1, 2] {
        let mut history = valid.to_vec();
        match invalid {
            0 => {
                let Some(JournalEvent::StepStarted { step: active, .. }) = history.get_mut(start)
                else {
                    return Err("missing adjacent start".into());
                };
                *active = vb_core::StepIdx::ZERO;
            }
            1 => {
                for event in history
                    .get_mut(first..start)
                    .ok_or("missing loop interval")?
                {
                    if let JournalEvent::StepSucceeded { step: control, .. } = event
                        && case.workflow.loop_region(*control).is_some()
                    {
                        *control = vb_core::StepIdx::ZERO;
                    }
                }
            }
            _ => {
                let Some(JournalEvent::ActionScheduledTicket { ticket, .. }) = history.last_mut()
                else {
                    return Err("missing second ticket".into());
                };
                ticket.seq = vb_core::SeqNo::new(2);
                ticket.idempotency_key = vb_core::action::compute_action_idempotency_key(
                    ticket.run,
                    ticket.run_attempt,
                    ticket.seq,
                    ticket.action,
                );
            }
        }
        ensure!(
            matches!(recover_checkpoint_prefix_summary(&history,&case.workflow),Err(RecoveryError::NonIdempotentActionBlocked {action:a,step:s}) if (a,s)==(action,step))
        )?;
    }
    Ok(())
}
fn drive_to_retry_timer(
    case: &OwnedCase,
    journal: &FjallJournal,
    runtime: &mut Runtime,
) -> TestResult<ActionTicket> {
    let step = action_step(case)?;
    let output = action_output(case)?;
    for (sequence, value) in INVOCATIONS
        .into_iter()
        .zip([Some(41), Some(42), Some(43), None])
    {
        let ticket = pending_action(runtime, journal, case, step, DRIVE_BOUND)?;
        try_assert_eq!(
            (
                ticket.seq.get(),
                ticket.attempt,
                ticket.run_attempt,
                ticket.capacity
            ),
            (sequence, 1, 1, 2)
        )?;
        if let Some(value) = value {
            runtime.complete_action_with_output(ticket, output_for(output, value)?)?;
        } else {
            runtime.fail_action(ticket, ActionFailure::from(ActionFailureCode::Timeout))?;
            runtime.tick_all()?;
            try_assert_eq!(
                runtime.inspect_run_state(RUN)?.frame.executed(),
                RETRY_CHARGE
            )?;
            return Ok(ticket);
        }
    }
    Err("expected the fourth invocation to fail".into())
}

fn compare_installed_state(
    cold: &Runtime,
    reference: &Runtime,
    decision: &ModelDecision,
) -> TestResult {
    let cold = cold.inspect_run_state(RUN)?;
    let reference = reference.inspect_run_state(RUN)?;
    ensure!(decision.accepted)?;
    try_assert_eq!(cold.frame.executed(), decision.charge)?;
    try_assert_eq!(cold.frame.executed(), RETRY_CHARGE)?;
    try_assert_eq!(cold.frame.checkpoint_v1(), reference.frame.checkpoint_v1())?;
    try_assert_eq!(cold.store.checkpoint_v1(), reference.store.checkpoint_v1())?;
    Ok(())
}

fn finish(
    case: &OwnedCase,
    journal: &FjallJournal,
    runtime: &mut Runtime,
    ticket: ActionTicket,
    oracle: &ModelOracle,
) -> TestResult {
    runtime.complete_action_with_output(ticket, output_for(action_output(case)?, 44)?)?;
    for _ in 0..DRIVE_BOUND {
        runtime.tick_all()?;
        if runtime.counters_snapshot().runs_completed == 1 {
            break;
        }
    }
    let events = journal.events_for_run_full(RUN)?;
    let tickets: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            JournalEvent::ActionScheduledTicket { ticket, .. } => {
                Some((ticket.seq.get(), ticket.attempt))
            }
            _ => None,
        })
        .collect();
    try_assert_eq!(tickets, [(2, 1), (5, 1), (12, 1), (15, 1), (15, 2)])?;
    try_assert_eq!(tickets, oracle.tickets)?;
    let product = runtime.recover_product(RUN)?;
    try_assert_eq!(product.cannot_resume_reason(), Some("terminal_state"))?;
    try_assert_eq!(product.summary().actions_scheduled, 5)?;
    try_assert_eq!(product.summary().actions_resolved, 5)?;
    try_assert_eq!(run_finished(&events)?, (SlotValue::I64(44), Taint::Clean))?;
    try_assert_eq!(runtime.counters_snapshot().runs_completed, 1)?;
    try_assert_eq!(runtime.counters_snapshot().steps_executed, FINAL_CHARGE)?;
    try_assert_eq!(
        runtime.counters_snapshot().steps_executed,
        oracle.final_charge
    )?;
    Ok(())
}

fn replace_timer_charge(case: &OwnedCase, event: &mut JournalEvent, charge: u64) -> TestResult {
    let JournalEvent::RetryTimerScheduled { timer, .. } = event else {
        return Err("expected retry timer at journal head".into());
    };
    let mut checkpoint: RunCheckpointV1 = postcard::from_bytes(&timer.checkpoint)?;
    checkpoint.frame.executed = charge;
    let checkpoint = postcard::to_allocvec(&checkpoint)?;
    try_assert_eq!(checkpoint.len(), timer.checkpoint.len())?;
    timer.checkpoint = checkpoint;
    timer.checkpoint_digest = *blake3::hash(&timer.checkpoint).as_bytes();
    timer.validate()?;
    super::case::replace_event(case, event)
}
