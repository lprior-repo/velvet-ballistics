use super::Check;
use super::fixtures::*;
use JournalEvent::*;
use vb_core::{ConstValue, RunId, SeqNo, SlotIdx, StepIdx, UtcTimestamp};
use vb_storage::{EventSeq, JournalEvent, compat};

fn steps(run: RunId, seq: EventSeq) -> Vec<JournalEvent> {
    let step = StepIdx::ZERO;
    let attempt = 1;
    vec![
        StepStarted {
            run,
            seq,
            step,
            attempt,
        },
        StepFailed {
            run,
            seq,
            step,
            attempt,
        },
        StepSucceeded {
            run,
            seq,
            step,
            output: SlotIdx::ZERO,
        },
        SlotWrittenEvent {
            run,
            seq,
            slot: SlotIdx::ZERO,
            value: None,
            extra: None,
            attempt,
        },
        WaitScheduledEvent {
            run,
            seq,
            step,
            attempt,
        },
        WaitResolvedEvent {
            run,
            seq,
            step,
            attempt,
        },
        AskScheduledEvent {
            run,
            seq,
            step,
            attempt,
        },
        AskAnsweredEvent {
            run,
            seq,
            step,
            attempt,
        },
        AskTimedOutEvent {
            run,
            seq,
            step,
            attempt,
        },
        RetryScheduledEvent {
            run,
            seq,
            step,
            attempt,
        },
        RetryCheckpoint {
            run,
            seq,
            step,
            attempt,
            payload_digest: [1; 32],
            payload: vec![1],
        },
    ]
}

fn ends(run: RunId, seq: EventSeq, timestamp: UtcTimestamp) -> Vec<JournalEvent> {
    let attempt = 1;
    vec![
        RunCancelled {
            run,
            seq,
            attempt,
            reason: None,
        },
        RunKilled { run, seq, attempt },
        RunFailedEvent { run, seq, attempt },
        RunFinished {
            run,
            seq,
            attempt,
            result: SlotIdx::ZERO,
        },
        RunResumed {
            run,
            seq,
            timestamp,
        },
        RunRetried {
            run,
            seq,
            timestamp,
        },
        RunAnswered {
            run,
            seq,
            timestamp,
            slot_idx: SlotIdx::ZERO,
            answer: ConstValue::I64(1),
        },
    ]
}

fn gates(run: RunId, seq: EventSeq, time: u64) -> Check<Vec<JournalEvent>> {
    let mut rows = Vec::new();
    for kind in [
        "GateOpenedEvent",
        "GateOpenedBoundEvent",
        "GateDecisionEvent",
        "GateDecisionBoundEvent",
    ] {
        let mut event = gate_event(kind, run, seq)?;
        match &mut event {
            GateOpenedEvent { opened_at_ms, .. } | GateOpenedBoundEvent { opened_at_ms, .. } => {
                *opened_at_ms = time
            }
            GateDecisionEvent { record, .. } => {
                record.opened_at_ms = time;
                record.decided_at_ms = time.checked_add(1).ok_or("gate decision time overflow")?;
            }
            GateDecisionBoundEvent { record, .. } => {
                record.record.opened_at_ms = time;
                record.record.decided_at_ms =
                    time.checked_add(1).ok_or("gate decision time overflow")?;
                record.opening_seq = vb_core::manual_gate::OpeningSeq::new(
                    seq.get().checked_sub(1).ok_or("missing opening sequence")?,
                );
            }
            _ => return Err("wrong gate fixture".into()),
        }
        rows.push(event);
    }
    Ok(rows)
}

// Move identity and wall-clock coordinates while keeping business data fixed.
pub(crate) fn rows(run_id: u32, index: u32, millis: u32) -> Check<Vec<JournalEvent>> {
    let run = RunId::new(u64::from(run_id));
    let seq = EventSeq::new(u64::from(index));
    let time = u64::from(millis);
    let mut ticket = ticket(RunId::new(1));
    ticket.run = run;
    ticket.seq = SeqNo::new(seq.get());
    let mut rows = steps(run, seq);
    rows.extend(ends(
        run,
        seq,
        UtcTimestamp::from_timestamp_millis(i64::from(millis)).ok_or("time")?,
    ));
    rows.extend(admission(run, seq));
    rows.extend(actions(run, seq, ticket)?);
    rows.extend(gates(run, seq, time)?);
    rows.push(continuation(run, seq, 1, 1)?);
    rows.push(PolicyDecisionEvent {
        run,
        seq,
        decision: policy(ticket),
    });
    rows.push(RetryTimerScheduled {
        run,
        seq,
        step: StepIdx::ZERO,
        attempt: 1,
        timer: timer(ticket, time)?,
    });
    rows.extend(metadata(run, seq, time)?);
    Ok(rows)
}

fn metadata(run: RunId, seq: EventSeq, time: u64) -> Check<[JournalEvent; 4]> {
    let digest = compat::schema_version_digest(compat::CURRENT_IR_VERSION);
    Ok([
        CompatibilityDecisionEvent {
            run,
            seq,
            decision: compat::decide_boundary(
                compat::artifact_ir_version_inputs(compat::CURRENT_IR_VERSION),
                digest,
                digest,
            ),
        },
        TenantAdmissionEvent {
            run,
            seq,
            tenant: vb_core::TenantId::new(1),
            cost_units: 1,
        },
        RunBudgetOriginEvent {
            run,
            seq,
            started_millis: time,
        },
        SuspensionDeadlineEvent {
            run,
            seq,
            step: StepIdx::ZERO,
            attempt: 1,
            schedule_seq: EventSeq::new(
                seq.get()
                    .checked_add(1)
                    .ok_or("schedule sequence overflow")?,
            ),
            deadline_unix_ms: time.checked_add(5).ok_or("suspension deadline overflow")?,
        },
    ])
}
