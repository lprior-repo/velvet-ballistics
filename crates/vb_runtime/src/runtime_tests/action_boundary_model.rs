use crate::RuntimeResult;
use crate::journal::RuntimeJournalEvent as E;
use crate::shard::{ResumeError, ResumeStatus};
use std::collections::{BTreeMap, BTreeSet};
use vb_storage::EventSeq;

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(90_001);
const FULL: RuntimeError = RuntimeError::JournalFull { capacity: 0 };

#[derive(Default)]
struct History {
    offered: String,
    accepted: String,
    refuse: bool,
    refused_row: Option<char>,
}

struct Journal {
    inner: VolatileRuntimeJournal,
    history: Mutex<History>,
}

impl RuntimeJournal for Journal {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        self.inner.durability_profile()
    }

    fn probe(&self) -> RuntimeResult<()> {
        self.inner.probe()
    }

    fn append(&self, event: E) -> RuntimeResult<()> {
        self.append_sequenced_batch(&[event], EventSeq::ZERO)
    }

    fn append_sequenced(&self, event: E, seq: EventSeq) -> RuntimeResult<()> {
        self.append_sequenced_batch(&[event], seq)
    }

    fn append_sequenced_batch(&self, events: &[E], seq: EventSeq) -> RuntimeResult<()> {
        if !events.iter().all(|event| event.run_id() == RUN) {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "unexpected_action_run",
            });
        }
        let failure_with_checkpoint = match events {
            [
                E::ActionFailed {
                    step: StepIdx::ZERO,
                    attempt: 1,
                    ..
                },
                E::RunFailed { attempt: 1, .. },
                E::RetryCheckpoint {
                    attempt: 2,
                    payload,
                    payload_digest,
                    ..
                },
            ] => blake3::hash(payload).as_bytes() == payload_digest,
            _ => false,
        };
        if failure_with_checkpoint {
            return self.offer("FK", events, seq);
        }
        let code = match events {
            [
                E::RunSubmitted { .. },
                E::RunAdmission { .. },
                E::RunBudgetOrigin { .. },
            ] => 'H',
            [E::Resumed { .. }] => 'R',
            [
                E::StepStarted {
                    step: StepIdx::ZERO,
                    ..
                },
                E::ActionScheduledTicket { ticket, .. },
            ] if ticket.attempt == 1 && ticket.fencing_token == 1 => 'S',
            [
                E::ActionCompletedEnvelope {
                    ticket,
                    output,
                    value,
                    ..
                },
            ] if ticket.fencing_token == 1
                && *output == SlotIdx::new(1)
                && *value
                    == postcard::to_allocvec(&SlotValue::I64(99))
                        .map_err(|_| RuntimeError::EncodeFailed)? =>
            {
                'C'
            }
            [
                E::StepStarted { step, .. },
                E::StepSucceeded { step: closed, .. },
                E::RunFinished { result, .. },
            ] if *step == StepIdx::new(1) && step == closed && *result == SlotIdx::new(1) => 'Z',
            [
                E::ActionFailed {
                    step: StepIdx::ZERO,
                    attempt: 1,
                    ..
                },
                E::RunFailed { attempt: 1, .. },
            ] => 'F',
            [
                E::RetryCheckpoint {
                    attempt: 2,
                    payload,
                    payload_digest,
                    ..
                },
            ] if blake3::hash(payload).as_bytes() == payload_digest => 'K',
            _ => {
                return Err(RuntimeError::UnsupportedOperation {
                    operation: "unexpected_action_batch",
                });
            }
        };
        let mut buffer = [0_u8; 4];
        self.offer(code.encode_utf8(&mut buffer), events, seq)
    }
}

impl Journal {
    fn offer(&self, codes: &str, events: &[E], seq: EventSeq) -> RuntimeResult<()> {
        let mut history = self
            .history
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?;
        history.offered.push_str(codes);
        // Reject the actual checkpoint, not the failure prefix. A split append
        // would make F visible before K is refused, which replay must detect.
        let target = match events.last() {
            Some(E::RetryCheckpoint { .. }) => Some('K'),
            Some(E::ActionScheduledTicket { .. }) => Some('S'),
            Some(E::ActionCompletedEnvelope { .. }) => Some('C'),
            _ => None,
        };
        if target.is_some() && std::mem::take(&mut history.refuse) {
            history.refused_row = target;
            return Err(FULL);
        }
        self.inner.append_sequenced_batch(events, seq)?;
        history.accepted.push_str(codes);
        Ok(())
    }
}

fn step(runtime: &mut Runtime, op: u8, first: bool) -> Check<&'static str> {
    let result = match op {
        b'C' | b'F' => {
            let ticket = runtime
                .lookup_pending_action_ticket(RUN, 0)
                .ok_or("missing pending ticket")?;
            if op == b'C' {
                let value = SlotValue::I64(99);
                runtime.complete_action_with_output(
                    ticket,
                    ActionOutputReady {
                        output_slot: SlotIdx::new(1),
                        value,
                        taint: Taint::Clean,
                        encoded_len: encoded_len(&value),
                    },
                )?;
            } else {
                runtime.fail_action(ticket, ActionFailureCode::Rejected.into())?;
            }
            return Ok("Ok");
        }
        b'S' | b's' if !first => match runtime.shards[0].handle_resume(RUN) {
            Ok(receipt) if receipt.status == ResumeStatus::Resumed => Ok(true),
            Err(ResumeError::JournalAppendFailedWithSource { source }) => Err(*source),
            other => return Err(format!("unexpected resume {other:?}").into()),
        },
        b'S' | b's' | b'I' | b'x' | b'Y' => runtime.tick_all(),
        _ => return Err("unknown action operation".into()),
    };
    match result {
        Ok(true) => Ok("Ok"),
        Err(error) if error == FULL => Ok("Full"),
        other => Err(format!("unexpected tick {other:?}").into()),
    }
}

fn replay<'a>(path: &'a str, model: &BTreeMap<&str, &str>, seen: &mut BTreeSet<&'a str>) -> Check {
    let journal = Arc::new(Journal {
        inner: VolatileRuntimeJournal::new(),
        history: Mutex::default(),
    });
    let mut runtime = Runtime::new(NonZeroUsize::MIN, runtime_config(), journal.clone())?;
    submit_action_then_finish(
        &runtime,
        RUN,
        action_then_finish_workflow().ok_or("workflow")?,
    )?;
    for (index, op) in path.bytes().enumerate() {
        let prefix = path.get(..=index).ok_or("invalid action prefix boundary")?;
        let before = active_frame(&runtime, RUN);
        let old = runtime.lookup_pending_action_ticket(RUN, 0);
        let start = {
            let mut history = journal.history.lock().map_err(|_| "history lock")?;
            history.offered.clear();
            history.refused_row = None;
            history.refuse = matches!(op, b's' | b'x');
            history.accepted.len()
        };
        let durable = journal.inner.snapshot()?;
        let result = step(&mut runtime, op, index == 0)?;
        let trace = runtime
            .drain_trace()
            .into_iter()
            .map(|event| match event {
                TraceEvent::RunSubmitted { run: RUN } => 'U',
                TraceEvent::StepStarted { run: RUN, .. } => 'B',
                TraceEvent::ActionScheduled { run: RUN, .. } => 'T',
                TraceEvent::SlotWritten { run: RUN, .. } => 'O',
                TraceEvent::ActionCompleted { run: RUN, .. } => 'C',
                TraceEvent::ActionFailed {
                    run: RUN,
                    code: ActionFailureCode::Rejected,
                    ..
                } => 'A',
                TraceEvent::RunFinished { run: RUN } | TraceEvent::RunFailed { run: RUN } => 'Z',
                _ => '?',
            })
            .collect::<String>();
        let ticket = runtime.lookup_pending_action_ticket(RUN, 0);
        let shard = &runtime.shards[0];
        let queued = shard.command_queue_len();
        let counters = runtime.counters_snapshot();
        let phase = match (
            counters.runs_completed,
            counters.runs_failed,
            ticket,
            queued,
        ) {
            (1, 0, None, 0) => "Completed",
            (0, 1, None, 0) => "Failed",
            (0, 0, Some(_), 0) => "Pending",
            (0, 0, Some(_), 1) if op == b'C' => "Complete",
            (0, 0, Some(_), 1) if op == b'F' => "Fail",
            (0, 0, None, 0) if op == b'I' => "Resume",
            (0, 0, None, 0) => "Rollback",
            _ => return Err(prefix.to_owned().into()),
        };
        let active = counters.runs_completed + counters.runs_failed == 0;
        check_assert_eq!(
            shard.runtime_state_get(RUN),
            active.then_some(RuntimeState::Resumable),
            "{prefix}"
        );
        check_assert_eq!(shard.run_state_contains(RUN), active, "{prefix}");
        let fenced = !shard.fencing_tokens.accepts(RUN, u64::MAX);
        if index > 0 && !matches!(op, b'S' | b'Y') {
            check_assert_eq!(ticket, old, "{prefix}");
            check_assert_eq!(active_frame(&runtime, RUN), before, "{prefix}");
        }
        let history = journal.history.lock().map_err(|_| "history lock")?;
        check_condition!(!history.refuse);
        if prefix.ends_with("Fx") {
            check_assert_eq!(journal.inner.snapshot()?, durable, "{prefix}");
            check_assert_eq!(history.refused_row, Some('K'), "{prefix}");
        }
        let actual = format!(
            "{result}|{}|{}|{trace}|{phase}|{}|{queued}|{}|{}",
            history.offered,
            history
                .accepted
                .get(start..)
                .ok_or("invalid accepted history boundary")?,
            u8::from(ticket.is_some()),
            u8::from(fenced),
            history.accepted
        );
        check_assert_eq!(
            model.get(prefix).copied(),
            Some(actual.as_str()),
            "{prefix}"
        );
        seen.insert(prefix);
    }
    Ok(())
}

#[test]
fn action_boundary_model_replays_tlc_effects() -> Check {
    let mut model = BTreeMap::new();
    for row in include_str!("../../tests/fixtures/action_boundary.txt").lines() {
        let (path, outcome) = row.split_once('|').ok_or(row)?;
        check_condition!(path.is_ascii() && model.insert(path, outcome).is_none());
    }
    let mut seen = BTreeSet::new();
    for path in model.keys().filter(|path| path.ends_with('Y')) {
        replay(path, &model, &mut seen)?;
    }
    check_assert_eq!(seen.len(), model.len());
    check_assert_eq!(model.keys().filter(|path| path.ends_with('Y')).count(), 114);
    Ok(())
}
