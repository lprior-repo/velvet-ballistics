#![forbid(unsafe_code)]

use super::super::support::{TestResult, run_finished};
use super::case::{OwnedCase, RUN, action_output, action_step, output_for, pending_action};
use std::sync::Arc;
use vb_core::{ActionFailureCode, ActionTicket, CompiledNodeKind as K, SlotValue, StepIdx, Taint};
use vb_runtime::runtime::Runtime;
use vb_storage::{FjallJournal, JournalEvent as E};
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq, try_assert_ne};

const SOURCE: &str = "version: velvet-ballistics/v1
name: nested_immediate_handler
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
                try_again: {max_attempts: 2, delay: '0ms'}
                on_error: {handler: recovered}
                then: join
                do: {action: '0', input: '$input.seed'}
              - id: recovered
                set: {output: recovery_signal, value: '99'}
              - id: join
                set: {output: body_result, value: '42'}
  - id: done
    finish: {result: '$step.outer'}
";

struct Live {
    journal: Arc<FjallJournal>,
    runtime: Runtime,
}

impl Live {
    fn restart(self, case: &OwnedCase, pending: ActionTicket) -> TestResult<Self> {
        let prefix = self.journal.events_for_run_full(RUN)?;
        let state = self.runtime.inspect_run_state(RUN)?;
        let attempts = state.action_attempts.clone();
        try_assert_eq!(
            attempts.get(pending.step.as_usize()),
            Some(&pending.attempt)
        )?;
        let frame = state.frame.checkpoint_v1();
        let store = state.store.checkpoint_v1();
        drop(self);
        let (journal, runtime) = case.recover()?;
        try_assert_eq!(journal.events_for_run_full(RUN)?, prefix)?;
        ensure!(runtime.is_pending_action_ticket(pending))?;
        let restored = runtime.inspect_run_state(RUN)?;
        try_assert_eq!(restored.action_attempts, attempts)?;
        try_assert_eq!(restored.frame.checkpoint_v1(), frame)?;
        try_assert_eq!(restored.store.checkpoint_v1(), store)?;
        Ok(Self { journal, runtime })
    }

    fn pending(&mut self, case: &OwnedCase) -> TestResult<ActionTicket> {
        pending_action(
            &mut self.runtime,
            &self.journal,
            case,
            action_step(case)?,
            64,
        )
    }

    fn retry(&mut self, case: &OwnedCase, first: ActionTicket) -> TestResult<ActionTicket> {
        self.runtime
            .fail_action(first, ActionFailureCode::Timeout.into())?;
        let retry = self.pending(case)?;
        try_assert_eq!((first.attempt, retry.attempt, retry.capacity), (1, 2, 2))?;
        try_assert_eq!(retry.seq, first.seq)?;
        try_assert_eq!(retry.run_attempt, first.run_attempt)?;
        Ok(retry)
    }
}

fn direct_handler(case: &OwnedCase) -> TestResult<StepIdx> {
    let work = case
        .workflow
        .node(action_step(case)?)
        .ok_or("missing action")?;
    let policy = work.retry.ok_or("missing action retry")?;
    try_assert_eq!((policy.max_attempts, policy.delay_ms), (2, 0))?;
    let handler = work
        .routing
        .error
        .handler()
        .ok_or("missing direct handler")?;
    check_owners(case, work.id, handler)?;
    Ok(handler)
}

fn check_owners(case: &OwnedCase, work: StepIdx, handler: StepIdx) -> TestResult {
    let parts = case.workflow.to_parts();
    ensure!(
        !parts
            .nodes
            .iter()
            .any(|n| matches!(n.kind, K::RetryCheck { .. } | K::ErrorHandler { .. }))
    )?;
    let owners = parts
        .nodes
        .iter()
        .filter_map(|n| case.workflow.loop_region(n.id))
        .filter(|r| r.body() <= work && work < handler && handler < r.control())
        .count();
    try_assert_eq!(owners, 2)?;
    Ok(())
}

// Exhaust once on each inner iteration. The first handler must cross the inner
// backedge, the second the outer one, without carrying an exhausted attempt.
fn drive(accepted_at_ms: u64, restart: bool) -> TestResult<Vec<E>> {
    let case = OwnedCase::new_at(RUN, SOURCE, accepted_at_ms)?;
    let handler = direct_handler(&case)?;
    let (journal, runtime) = case.activate()?;
    let mut live = Live { journal, runtime };
    let mut first = live.pending(&case)?;
    for count in 1..=2 {
        let retry = live.retry(&case, first)?;
        if restart {
            live = live.restart(&case, retry)?;
        }
        live.runtime
            .fail_action(retry, ActionFailureCode::Timeout.into())?;
        first = live.pending(&case)?;
        ensure!(first.seq > retry.seq && first.fencing_token > retry.fencing_token)?;
        try_assert_ne!(first.idempotency_key, retry.idempotency_key)?;
        try_assert_eq!((first.run_attempt, first.attempt), (1, 1))?;
        check_rearmed(&live, handler, count)?;
        if restart {
            live = live.restart(&case, first)?;
        }
    }
    finish(live, &case, first, handler)
}

fn check_rearmed(live: &Live, handler: StepIdx, count: usize) -> TestResult {
    let rows = live.journal.events_for_run_full(RUN)?;
    try_assert_eq!(handler_count(&rows, handler), count)?;
    let state = live.runtime.inspect_run_state(RUN)?;
    try_assert_eq!(
        state.frame.step_state(handler)?,
        vb_core::StepState::Pending
    )?;
    Ok(())
}

fn handler_count(rows: &[E], handler: StepIdx) -> usize {
    rows.iter()
        .filter(|e| matches!(e, E::StepSucceeded { step, .. } if *step == handler))
        .count()
}

fn finish(
    mut live: Live,
    case: &OwnedCase,
    first: ActionTicket,
    handler: StepIdx,
) -> TestResult<Vec<E>> {
    let output = action_output(case)?;
    live.runtime
        .complete_action_with_output(first, output_for(output, 43)?)?;
    let last = live.pending(case)?;
    try_assert_eq!(last.attempt, 1)?;
    live.runtime
        .complete_action_with_output(last, output_for(output, 44)?)?;
    for _ in 0..64 {
        live.runtime.tick_all()?;
        if live.runtime.counters_snapshot().runs_completed == 1 {
            break;
        }
    }
    check_terminal(live, handler)
}

fn check_terminal(live: Live, handler: StepIdx) -> TestResult<Vec<E>> {
    let rows = live.journal.events_for_run_full(RUN)?;
    try_assert_eq!(run_finished(&rows)?, (SlotValue::I64(42), Taint::Clean))?;
    try_assert_eq!(handler_count(&rows, handler), 2)?;
    ensure!(
        !rows
            .iter()
            .any(|e| matches!(e, E::RetryTimerScheduled { .. }))
    )?;
    let terminal = live.runtime.recover_product(RUN)?;
    try_assert_eq!(terminal.cannot_resume_reason(), Some("terminal_state"))?;
    try_assert_eq!(terminal.summary().actions_scheduled, 6)?;
    try_assert_eq!(terminal.summary().actions_resolved, 6)?;
    Ok(rows)
}

#[test]
fn nested_immediate_attempt_two_rearms_handler_across_both_backedges_after_restart() -> TestResult {
    // Share only the submission clock, so even the persisted budget origin must match.
    let accepted_at_ms = super::case::now_ms()?;
    let uninterrupted = drive(accepted_at_ms, false)?;
    let restarted = drive(accepted_at_ms, true)?;
    try_assert_eq!(restarted, uninterrupted)?;
    Ok(())
}
