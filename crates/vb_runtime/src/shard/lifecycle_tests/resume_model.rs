use super::{recovery_test_open_gate, small_config, submit_run, wait_workflow};
use crate::journal::{RuntimeJournal, RuntimeJournalEvent as Event, VolatileRuntimeJournal};
use crate::shard::{
    PendingTimer, PendingTimerKind, ResumeError, ResumeStatus, RuntimeEvent, RuntimeState, Shard,
    helpers::timer::with_test_time, transitions::APPLIED,
};
use crate::{RuntimeError, RuntimeResult};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use vb_core::ids::{RunId, StepIdx};
use vb_core::manual_gate::{ApproverId, GateId, ManualGate};
use vb_storage::EventSeq;

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(60_001);

struct ResumeJournal {
    accepted: VolatileRuntimeJournal,
    attempted: Mutex<Vec<Event>>,
    refuse: Option<&'static str>,
    gates: Mutex<Vec<GateId>>,
}

impl RuntimeJournal for ResumeJournal {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        self.accepted.durability_profile()
    }
    fn append(&self, event: Event) -> RuntimeResult<()> {
        self.append_sequenced_batch(&[event], EventSeq::ZERO)
    }
    fn append_sequenced(&self, event: Event, seq: EventSeq) -> RuntimeResult<()> {
        self.append_sequenced_batch(&[event], seq)
    }
    fn append_sequenced_batch(&self, events: &[Event], seq: EventSeq) -> RuntimeResult<()> {
        if APPLIED.with_borrow(|trace| trace.is_some()) {
            if !APPLIED
                .with_borrow(|trace| trace.as_deref() == Some(&[(RUN, RuntimeEvent::Resume)][..]))
            {
                return Err(RuntimeError::UnsupportedOperation {
                    operation: "append without exact resume trace",
                });
            }
            self.attempted
                .lock()
                .map_err(|_| RuntimeError::JournalPoisoned)?
                .extend_from_slice(events);
            if events.iter().any(|event| Some(event.kind()) == self.refuse) {
                return Err(RuntimeError::EncodeFailed);
            }
        }
        self.accepted.append_sequenced_batch(events, seq)
    }
    fn append_gate_opened_strict(
        &self,
        gate: ManualGate,
        _: u64,
        _: ApproverId,
        _: EventSeq,
    ) -> RuntimeResult<()> {
        if gate.run != RUN {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "open gate for wrong run",
            });
        }
        self.gates
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?
            .push(gate.id);
        Ok(())
    }
    fn probe(&self) -> RuntimeResult<()> {
        self.accepted.probe()
    }
}

fn check_eq<T: PartialEq + std::fmt::Debug>(case: &str, actual: T, expected: T) -> Check {
    if actual != expected {
        return Err(format!("{case}: expected {expected:?}, got {actual:?}").into());
    }
    Ok(())
}

fn codes(value: &str) -> impl Iterator<Item = &str> {
    value.split(',').filter(move |_| value != "-")
}

fn timer_at(start: Instant, code: &str) -> Check<Option<PendingTimer>> {
    if code == "-" {
        return Ok(None);
    }
    let mut parts = code.split(':');
    check_eq(code, parts.next(), Some("Wait"))?;
    let timer = PendingTimer {
        step: StepIdx::new(parts.next().ok_or("missing timer step")?.parse()?),
        kind: PendingTimerKind::Wait,
        generation: parts.next().ok_or("missing generation")?.parse()?,
        deadline: start + Duration::from_millis(parts.next().ok_or("missing deadline")?.parse()?),
    };
    check_eq(code, parts.next(), None)?;
    Ok(Some(timer))
}

fn execute(row: [&'static str; 9], start: Instant) -> Check {
    let [
        case,
        result,
        state,
        attempted,
        accepted,
        events,
        action,
        prior,
        timer,
    ] = row;
    let journal = Arc::new(ResumeJournal {
        accepted: VolatileRuntimeJournal::new(),
        attempted: Mutex::default(),
        refuse: match case {
            "unarmed-append-refusal" => Some("Resumed"),
            "unarmed-drive-refusal" => Some("WaitScheduled"),
            _ => None,
        },
        gates: Mutex::default(),
    });
    let mut config = small_config();
    let waiting = matches!(
        case,
        "live-wait" | "unarmed" | "unarmed-append-refusal" | "unarmed-drive-refusal"
    );
    if !waiting {
        config.step_budget_per_tick = 1;
    }
    let mut shard = Shard::new_with_journal(config, journal.clone())?;
    if case != "missing" {
        submit_run(
            &mut shard,
            RUN,
            wait_workflow().ok_or("invalid wait workflow")?,
            &[],
        );
    }
    let initial = match case {
        "missing" => None,
        "already-running" => Some(RuntimeState::Running),
        "not-resumable" => {
            shard.apply(RUN, RuntimeEvent::Resume)?;
            Some(RuntimeState::Resuming)
        }
        "gate-open" => {
            let open = recovery_test_open_gate(RUN, 77).map_err(|e| e.to_string())?;
            shard.open_gate(open.gate, open.opened_at_ms, open.requester)?;
            Some(RuntimeState::Resumable)
        }
        _ if waiting => Some(RuntimeState::Resumable),
        _ => return Err(case.into()),
    };
    if case.starts_with("unarmed") {
        // Unarmed: the suspension has no live boundary, so resume must drive it.
        let _removed_timer = shard.pending_timer_remove(RUN);
    }
    check_eq(case, shard.runtime_state_get(RUN), initial)?;
    check_eq(case, shard.pending_action_get(RUN).is_none(), true)?;
    check_eq(case, shard.pending_timer_get(RUN), timer_at(start, prior)?)?;
    let before = journal.accepted.snapshot()?;
    APPLIED.set(Some(Vec::new()));
    let actual = with_test_time(start + Duration::from_millis(4), Some(1_004), || {
        shard.handle_resume(RUN)
    });
    let trace = APPLIED.take().ok_or("missing resume trace")?;
    let expected = codes(events)
        .map(|code| {
            Ok((
                RUN,
                match code {
                    "Resume" => RuntimeEvent::Resume,
                    "ResumeRollback" => RuntimeEvent::ResumeRollback,
                    "AwaitTimer" => RuntimeEvent::AwaitTimer,
                    _ => return Err(code),
                },
            ))
        })
        .collect::<Result<Vec<_>, _>>()?;
    check_eq(case, trace, expected)?;
    let attempts = journal.attempted.lock().map_err(|_| "attempt lock")?;
    if !attempts.iter().map(Event::kind).eq(codes(attempted)) {
        return Err(format!("{case}: unexpected attempts: {attempts:?}").into());
    }
    for event in attempts.iter() {
        match event {
            Event::Resumed {
                run: RUN,
                timestamp,
            } => {
                if let Ok(receipt) = &actual {
                    check_eq(case, receipt.timestamp, *timestamp)?;
                }
            }
            Event::StepStarted {
                run: RUN,
                step,
                attempt: 1,
            }
            | Event::WaitScheduled { run: RUN, step }
                if *step == StepIdx::new(1) => {}
            _ => return Err(format!("unexpected {event:?}").into()),
        }
    }
    let after = journal.accepted.snapshot()?;
    let writes = after
        .strip_prefix(before.as_slice())
        .ok_or("journal history changed")?;
    if !writes.iter().map(Event::kind).eq(codes(accepted)) {
        return Err(format!("{case}: unexpected writes: {writes:?}").into());
    }
    check_eq(case, attempts.starts_with(writes), true)?;
    let gate = (case == "gate-open").then_some(GateId::new(77));
    check_eq(case, shard.open_gate_for(RUN), gate)?;
    check_eq(
        case,
        journal.gates.lock().map_err(|_| "gate lock")?.as_slice(),
        gate.as_slice(),
    )?;
    let observed = match actual {
        Ok(receipt) if receipt.run_id == RUN => match receipt.status {
            ResumeStatus::Resumed => "Resumed",
            ResumeStatus::AlreadyRunning => "AlreadyRunning",
            ResumeStatus::AlreadySuspended => "AlreadySuspended",
        },
        Err(ResumeError::RunIdNotFound { run_id: RUN }) => "NotFound",
        Err(ResumeError::NotResumable {
            run_id: RUN,
            current_state: RuntimeState::Resuming,
        }) => "NotResumable",
        Err(ResumeError::GateOpen { run_id: RUN, gate }) if gate == GateId::new(77) => "GateOpen",
        Err(ResumeError::JournalAppendFailedWithSource { source })
            if *source == RuntimeError::EncodeFailed =>
        {
            match &attempts[writes.len()..] {
                [Event::Resumed { .. }] => "AppendFailed",
                [Event::StepStarted { .. }, Event::WaitScheduled { .. }] => "DriveFailed",
                _ => return Err("missing rejected write".into()),
            }
        }
        other => return Err(format!("{case}: unexpected {other:?}").into()),
    };
    check_eq(case, observed, result)?;
    let expected_state = match state {
        "Resumable" => Some(RuntimeState::Resumable),
        "Running" => Some(RuntimeState::Running),
        "Resuming" => Some(RuntimeState::Resuming),
        "Missing" => None,
        _ => return Err(state.into()),
    };
    check_eq(case, shard.runtime_state_get(RUN), expected_state)?;
    check_eq(
        case,
        u8::from(shard.pending_action_get(RUN).is_some()),
        action.parse::<u8>()?,
    )?;
    check_eq(case, shard.pending_timer_get(RUN), timer_at(start, timer)?)?;
    Ok(())
}

#[test]
fn resume_model_replays_tlc_journal_outcomes() -> Check {
    let mut cases = std::collections::BTreeSet::new();
    for line in include_str!("../../../tests/fixtures/resume_model.txt").lines() {
        let row: [_; 9] = line
            .split('|')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| line)?;
        if !cases.insert(row[0]) {
            return Err(format!("duplicate case: {}", row[0]).into());
        }
        let start = Instant::now();
        with_test_time(start, Some(1_000), || execute(row, start))?;
    }
    check_eq("resume case count", cases.len(), 8)
}
