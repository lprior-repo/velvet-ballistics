#![forbid(unsafe_code)]

use std::sync::Arc;
use std::time::{Duration, Instant};
use vb_core::{CompiledNodeKind, RunId, StepIdx};
use vb_runtime::runtime::Runtime;
use vb_storage::{FjallJournal, JournalEvent, retry_timer::RetryTimerV1};
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq, try_assert_ne};

use super::super::support::TestResult;
pub(super) use super::owned::{
    OwnedCase, RUN, action_output, action_step, now_ms, output_for, pending_action,
};

pub(super) const OTHER_RUN: RunId = RunId::new(4_713_032);
pub(super) const SOURCE: &str = "version: velvet-ballistics/v1\nname: repeat_retry_handler\nwhen: {manual: {}}\ninputs: {seed: {is: number, min: 0, max: 100}}\nsteps:\n  - id: outer\n    repeat:\n      max_attempts: 2\n      steps:\n        - id: work\n          try_again: {max_attempts: 2, delay: '25ms'}\n          on_error: {handler: recovered}\n          then: success\n          do: {action: '0', input: '$input.seed'}\n        - id: recovered\n          set: {output: recovery_signal, value: '99'}\n          then: join\n        - id: success\n          set: {output: continuation, value: '$step.work + 1'}\n          then: join\n        - id: join\n          set: {output: body_result, value: '42'}\n  - id: done\n    finish: {result: '$step.outer'}\n";
pub(super) const RETRY_ONLY_SOURCE: &str = "version: velvet-ballistics/v1\nname: repeat_retry_only_control\nwhen: {manual: {}}\ninputs: {seed: {is: number, min: 0, max: 100}}\nsteps:\n  - id: outer\n    repeat:\n      max_attempts: 2\n      steps:\n        - id: work\n          try_again: {max_attempts: 2, delay: '25ms'}\n          do: {action: '0', input: '$input.seed'}\n  - id: done\n    finish: {result: '$step.outer'}\n";

impl OwnedCase {
    pub(super) fn new(run: RunId) -> TestResult<Self> {
        Self::new_from_source(run, SOURCE)
    }

    pub(super) fn recover(&self) -> TestResult<(Arc<FjallJournal>, Runtime)> {
        let (journal, mut runtime) = self.open()?;
        match runtime
            .recover_product(self.run)
            .map_err(|error| format!("recover product failed: {error:?}"))?
        {
            vb_runtime::recovery::RuntimeRecoveryProduct::Resumable(_) => {}
            other => return Err(format!("retry prefix not resumable: {other:?}").into()),
        }
        runtime
            .recover_and_resume(self.run)
            .map_err(|error| format!("recover and resume failed: {error:?}"))?;
        runtime.tick_all()?;
        Ok((journal, runtime))
    }
}

pub(super) fn retry_timer(
    events: &[JournalEvent],
    ticket: vb_core::ActionTicket,
) -> TestResult<RetryTimerV1> {
    let timer = events
        .iter()
        .find_map(|event| match event {
            JournalEvent::RetryTimerScheduled { timer, .. } if timer.failed_ticket == ticket => {
                Some(timer.clone())
            }
            _ => None,
        })
        .ok_or_else(|| {
            format!("durable retry timer missing for failed ticket; events={events:?}")
        })?;
    timer.validate()?;
    try_assert_eq!(
        timer.next_attempt,
        ticket.attempt.checked_add(1).ok_or("attempt overflow")?
    )?;
    ensure!(timer.generation > 0)?;
    Ok(timer)
}

pub(super) fn wait_for_retry(
    runtime: &mut Runtime,
    journal: &FjallJournal,
    case: &OwnedCase,
    step: StepIdx,
    timer: &RetryTimerV1,
) -> TestResult<vb_core::ActionTicket> {
    let now = now_ms()?;
    if timer.deadline_unix_ms.saturating_sub(now) > 1_000 {
        return Err("fixture retry deadline exceeded its bounded delay".into());
    }
    let entry = runtime
        .capture_timer_entry(case.run)
        .map_err(|error| format!("capture retry timer: {error:?}"))?;
    if entry.generation != timer.generation {
        return Err("captured retry timer generation differs from the journal".into());
    }
    let delay = entry.deadline.saturating_duration_since(Instant::now());
    if delay > Duration::from_secs(1) {
        return Err("captured retry deadline exceeded its bounded delay".into());
    }
    std::thread::sleep(delay.saturating_add(Duration::from_millis(1)));
    runtime
        .timer_entry_fired(entry)
        .map_err(|error| format!("fire retry timer: {error:?}"))?;
    runtime
        .tick_all()
        .map_err(|error| format!("process retry timer: {error:?}"))?;
    let bound = usize::from(case.workflow.node_count())
        .checked_mul(64)
        .ok_or("drive bound overflow")?;
    let ticket = pending_action(runtime, journal, case, step, bound)?;
    try_assert_eq!(ticket.attempt, timer.next_attempt)?;
    try_assert_eq!(ticket.run_attempt, timer.failed_ticket.run_attempt)?;
    try_assert_eq!(ticket.capacity, timer.failed_ticket.capacity)?;
    try_assert_eq!(ticket.seq, timer.failed_ticket.seq)?;
    try_assert_ne!(ticket, timer.failed_ticket)?;
    Ok(ticket)
}

pub(super) fn replace_event(case: &OwnedCase, event: &JournalEvent) -> TestResult {
    use vb_storage::constants;
    try_assert_eq!(case.run, event.run_id())?;
    let bytes = vb_storage::encode_record(
        constants::MAGIC_JOURNAL_EVENT,
        event.record_kind(),
        event.seq().get(),
        event,
        constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let db = fjall::Database::builder(case.directory.path()).open()?;
    let rows = db.keyspace(
        constants::KEYSPACE_RUN_EVENT,
        fjall::KeyspaceCreateOptions::default,
    )?;
    let key = vb_storage::keys::run_event_key(case.run, event.seq())?;
    ensure!(rows.contains_key(key)?)?;
    rows.insert(key, bytes)?;
    db.persist(fjall::PersistMode::SyncAll)?;
    Ok(())
}

pub(super) fn truncate_events_after(
    case: &OwnedCase,
    seq: vb_storage::EventSeq,
    last: vb_storage::EventSeq,
) -> TestResult {
    use vb_storage::constants;
    let Some(first) = seq.get().checked_add(1) else {
        return Ok(());
    };
    if first > last.get() {
        return Ok(());
    }
    let db = fjall::Database::builder(case.directory.path()).open()?;
    let rows = db.keyspace(
        constants::KEYSPACE_RUN_EVENT,
        fjall::KeyspaceCreateOptions::default,
    )?;
    for raw in first..=last.get() {
        rows.remove(vb_storage::keys::run_event_key(
            case.run,
            vb_storage::EventSeq::new(raw),
        )?)?;
    }
    db.persist(fjall::PersistMode::SyncAll)?;
    Ok(())
}

pub(super) fn count(events: &[JournalEvent], predicate: impl Fn(&JournalEvent) -> bool) -> usize {
    events.iter().filter(|event| predicate(event)).count()
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct RetryBatches {
    timer: Vec<String>,
    issued: Vec<String>,
}

pub(super) fn check_retry_history(
    case: &OwnedCase,
    events: &[JournalEvent],
    expected: &[(u64, u16, u64)],
    batches: &RetryBatches,
) -> TestResult {
    let step = action_step(case)?;
    let node = case.workflow.node(step).ok_or("missing action node")?;
    let CompiledNodeKind::Do { action, input } = node.kind else {
        return Err("expected action".into());
    };
    let output = action_output(case)?;
    let mut scheduled = expected.iter();
    let mut abi = None;
    let mut delayed = None;
    for (index, event) in events.iter().enumerate() {
        try_assert_eq!(event.run_id(), case.run)?;
        try_assert_eq!(event.seq().get(), u64::try_from(index)?)?;
        match event {
            JournalEvent::ActionScheduledTicket {
                ticket,
                input: found,
                output: slot,
                action_abi_digest,
                ..
            } => {
                try_assert_eq!((*found, *slot), (input, output))?;
                let first = abi.get_or_insert(*action_abi_digest);
                try_assert_eq!(*action_abi_digest, *first)?;
                let &(seq, attempt, fence) = scheduled.next().ok_or("unexpected ticket")?;
                let seq = vb_core::ids::SeqNo::new(seq);
                try_assert_eq!(
                    *ticket,
                    vb_core::ActionTicket {
                        run: case.run,
                        step,
                        seq,
                        action,
                        run_attempt: 1,
                        attempt,
                        idempotency_key: vb_core::action::compute_step_action_key(
                            case.run, 1, step, seq, action
                        ),
                        capacity: 2,
                        fencing_token: fence,
                    }
                )?;
            }
            JournalEvent::RetryTimerScheduled { timer, seq, .. } => {
                ensure!(delayed.replace(index).is_none())?;
                try_assert_eq!(timer.generation, seq.get())?;
                let [
                    ..,
                    JournalEvent::ActionScheduledTicket { ticket, .. },
                    JournalEvent::ActionFailedEvent {
                        step: failed,
                        action: id,
                        attempt,
                        ..
                    },
                ] = events.get(..index).ok_or("missing failure prefix")?
                else {
                    return Err("delay was not scheduled next to its failed ticket".into());
                };
                try_assert_eq!(timer.failed_ticket, *ticket)?;
                try_assert_eq!((*failed, *id, *attempt), (step, action, ticket.attempt))?;
                try_assert_eq!(batches.timer.as_slice(), ["Failure", "Schedule"])?;
            }
            _ => {}
        }
    }
    if let Some(extra) = scheduled.next() {
        return Err(format!("unexpected extra action ticket: {extra:?}").into());
    }
    let start = delayed
        .and_then(|i| i.checked_add(1))
        .ok_or("missing timer")?;
    let [
        JournalEvent::StepStarted {
            step: started,
            attempt: 1,
            ..
        },
        JournalEvent::WaitResolvedEvent {
            step: resolved,
            attempt: 1,
            ..
        },
        JournalEvent::ActionScheduledTicket { ticket, .. },
        ..,
    ] = events.get(start..).ok_or("missing reissue")?
    else {
        return Err("non-atomic retry resolution".into());
    };
    try_assert_eq!((*started, *resolved, ticket.attempt), (step, step, 2))?;
    try_assert_eq!(batches.issued.as_slice(), ["Start", "Resolve", "Reissue"])?;
    Ok(())
}
