//! Shared property strategies and deterministic run-event builders used by the
//! storage recovery law suites.

// Shared Proptest Strategies

use proptest::prelude::*;
use vb_core::{ActionId, RunId, SlotIdx, SlotValue, StepIdx, TenantId, WorkflowDigest};
use vb_storage::constants::DIGEST_BYTES;
use vb_storage::recovery::RunSnapshot;
use vb_storage::{EventSeq, JournalEvent};

pub(crate) fn arb_valid_run_raw() -> impl Strategy<Value = u64> {
    1u64..=u64::MAX
}

pub(crate) fn arb_valid_seq_raw() -> impl Strategy<Value = u64> {
    0u64..u64::MAX
}

pub(crate) fn arb_run_id() -> impl Strategy<Value = RunId> {
    arb_valid_run_raw().prop_map(RunId::new)
}

pub(crate) fn arb_event_seq() -> impl Strategy<Value = EventSeq> {
    arb_valid_seq_raw().prop_map(EventSeq::new)
}

pub(crate) fn arb_attempt() -> impl Strategy<Value = u16> {
    1u16..=u16::MAX
}

pub(crate) fn arb_step() -> impl Strategy<Value = StepIdx> {
    any::<u16>().prop_map(StepIdx::new)
}

pub(crate) fn arb_slot() -> impl Strategy<Value = SlotIdx> {
    any::<u16>().prop_map(SlotIdx::new)
}

pub(crate) fn arb_action() -> impl Strategy<Value = ActionId> {
    any::<u16>().prop_map(ActionId::new)
}

pub(crate) fn arb_digest() -> impl Strategy<Value = WorkflowDigest> {
    any::<[u8; DIGEST_BYTES]>().prop_map(WorkflowDigest::from_bytes)
}

pub(crate) fn arb_opt_bytes() -> impl Strategy<Value = Option<Vec<u8>>> {
    prop::option::of(prop::collection::vec(any::<u8>(), 0..=128))
}

pub(crate) fn arb_lifecycle_event() -> impl Strategy<Value = JournalEvent> {
    prop_oneof![
        (arb_run_id(), arb_event_seq(), arb_digest()).prop_map(|(run, seq, workflow)| {
            JournalEvent::RunAccepted { run, seq, workflow }
        }),
        (
            arb_run_id(),
            arb_event_seq(),
            arb_attempt(),
            prop::option::of("[a-zA-Z0-9 _-]{0,48}"),
        )
            .prop_map(|(run, seq, attempt, reason)| JournalEvent::RunCancelled {
                run,
                seq,
                attempt,
                reason,
            }),
        (arb_run_id(), arb_event_seq(), arb_attempt()).prop_map(|(run, seq, attempt)| {
            JournalEvent::RunKilled { run, seq, attempt }
        }),
        (arb_run_id(), arb_event_seq(), arb_slot(), arb_attempt()).prop_map(
            |(run, seq, result, attempt)| JournalEvent::RunFinished {
                run,
                seq,
                result,
                attempt,
            },
        ),
        (arb_run_id(), arb_event_seq(), arb_attempt()).prop_map(|(run, seq, attempt)| {
            JournalEvent::RunFailedEvent { run, seq, attempt }
        }),
        (arb_run_id(), arb_event_seq(), any::<u64>(), any::<u64>()).prop_map(
            |(run, seq, tenant_raw, cost_units)| JournalEvent::TenantAdmissionEvent {
                run,
                seq,
                tenant: TenantId::new(tenant_raw),
                cost_units,
            },
        ),
        (arb_run_id(), arb_event_seq(), any::<u64>()).prop_map(|(run, seq, started_millis)| {
            JournalEvent::RunBudgetOriginEvent {
                run,
                seq,
                started_millis,
            }
        }),
    ]
}

pub(crate) fn arb_step_action_event() -> impl Strategy<Value = JournalEvent> {
    prop_oneof![
        (arb_run_id(), arb_event_seq(), arb_step(), arb_attempt()).prop_map(
            |(run, seq, step, attempt)| JournalEvent::StepStarted {
                run,
                seq,
                step,
                attempt,
            },
        ),
        (arb_run_id(), arb_event_seq(), arb_step(), arb_slot()).prop_map(
            |(run, seq, step, output)| JournalEvent::StepSucceeded {
                run,
                seq,
                step,
                output,
            },
        ),
        (arb_run_id(), arb_event_seq(), arb_step(), arb_attempt()).prop_map(
            |(run, seq, step, attempt)| JournalEvent::StepFailed {
                run,
                seq,
                step,
                attempt,
            },
        ),
        (
            arb_run_id(),
            arb_event_seq(),
            arb_step(),
            arb_action(),
            arb_attempt(),
        )
            .prop_map(|(run, seq, step, action, attempt)| {
                JournalEvent::ActionScheduled {
                    run,
                    seq,
                    step,
                    action,
                    attempt,
                }
            }),
        (
            arb_run_id(),
            arb_event_seq(),
            arb_step(),
            arb_action(),
            arb_attempt(),
        )
            .prop_map(|(run, seq, step, action, attempt)| {
                JournalEvent::ActionCompletedEvent {
                    run,
                    seq,
                    step,
                    action,
                    attempt,
                }
            }),
        (
            arb_run_id(),
            arb_event_seq(),
            arb_step(),
            arb_action(),
            arb_attempt(),
        )
            .prop_map(|(run, seq, step, action, attempt)| {
                JournalEvent::ActionFailedEvent {
                    run,
                    seq,
                    step,
                    action,
                    attempt,
                }
            }),
        (
            arb_run_id(),
            arb_event_seq(),
            arb_slot(),
            arb_opt_bytes(),
            arb_opt_bytes(),
            arb_attempt(),
        )
            .prop_map(|(run, seq, slot, value, extra, attempt)| {
                JournalEvent::SlotWrittenEvent {
                    run,
                    seq,
                    slot,
                    value,
                    extra,
                    attempt,
                }
            }),
    ]
}

pub(crate) fn arb_wait_ask_retry_event() -> impl Strategy<Value = JournalEvent> {
    prop_oneof![
        (arb_run_id(), arb_event_seq(), arb_step(), arb_attempt()).prop_map(
            |(run, seq, step, attempt)| JournalEvent::WaitScheduledEvent {
                run,
                seq,
                step,
                attempt,
            },
        ),
        (arb_run_id(), arb_event_seq(), arb_step(), arb_attempt()).prop_map(
            |(run, seq, step, attempt)| JournalEvent::WaitResolvedEvent {
                run,
                seq,
                step,
                attempt,
            },
        ),
        (arb_run_id(), arb_event_seq(), arb_step(), arb_attempt()).prop_map(
            |(run, seq, step, attempt)| JournalEvent::AskScheduledEvent {
                run,
                seq,
                step,
                attempt,
            },
        ),
        (arb_run_id(), arb_event_seq(), arb_step(), arb_attempt()).prop_map(
            |(run, seq, step, attempt)| JournalEvent::AskAnsweredEvent {
                run,
                seq,
                step,
                attempt,
            },
        ),
        (arb_run_id(), arb_event_seq(), arb_step(), arb_attempt()).prop_map(
            |(run, seq, step, attempt)| JournalEvent::AskTimedOutEvent {
                run,
                seq,
                step,
                attempt,
            },
        ),
        (arb_run_id(), arb_event_seq(), arb_step(), arb_attempt()).prop_map(
            |(run, seq, step, attempt)| JournalEvent::RetryScheduledEvent {
                run,
                seq,
                step,
                attempt,
            },
        ),
        (
            arb_run_id(),
            arb_event_seq(),
            arb_attempt(),
            arb_step(),
            prop::collection::vec(any::<u8>(), 0..=128),
        )
            .prop_map(|(run, seq, attempt, step, payload)| {
                let payload_digest = *blake3::hash(&payload).as_bytes();
                JournalEvent::RetryCheckpoint {
                    run,
                    seq,
                    attempt,
                    step,
                    payload_digest,
                    payload,
                }
            }),
    ]
}

pub(crate) fn arb_journal_event() -> impl Strategy<Value = JournalEvent> {
    prop_oneof![
        arb_lifecycle_event(),
        arb_step_action_event(),
        arb_wait_ask_retry_event(),
    ]
}

pub(crate) fn arb_run_snapshot() -> impl Strategy<Value = RunSnapshot> {
    (
        arb_run_id(),
        arb_event_seq(),
        arb_digest(),
        prop::collection::vec(any::<u8>(), 0..=256),
        prop::collection::vec(any::<u8>(), 0..=256),
    )
        .prop_map(|(run, seq, workflow, slots, taint)| RunSnapshot {
            run,
            seq,
            workflow,
            slots,
            taint,
        })
}

#[derive(Debug, Clone)]
pub(crate) enum RecoveryStepOp {
    StepStarted,
    StepSucceeded,
    StepFailed,
    SlotNull,
    SlotBool(bool),
    SlotI64(i64),
    ActionComplete,
    ActionFail,
    WaitResolve,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum TerminalChoice {
    None,
    Finished,
    Cancelled,
}

pub(crate) fn arb_recovery_step_op() -> impl Strategy<Value = RecoveryStepOp> {
    prop_oneof![
        Just(RecoveryStepOp::StepStarted),
        Just(RecoveryStepOp::StepSucceeded),
        Just(RecoveryStepOp::StepFailed),
        Just(RecoveryStepOp::SlotNull),
        any::<bool>().prop_map(RecoveryStepOp::SlotBool),
        any::<i64>().prop_map(RecoveryStepOp::SlotI64),
        Just(RecoveryStepOp::ActionComplete),
        Just(RecoveryStepOp::ActionFail),
        Just(RecoveryStepOp::WaitResolve),
    ]
}

pub(crate) fn arb_terminal_choice() -> impl Strategy<Value = TerminalChoice> {
    prop_oneof![
        Just(TerminalChoice::None),
        Just(TerminalChoice::Finished),
        Just(TerminalChoice::Cancelled),
    ]
}

pub(crate) fn push_event(
    events: &mut Vec<JournalEvent>,
    next_seq: &mut u64,
    build: impl FnOnce(EventSeq) -> JournalEvent,
) -> Option<()> {
    let seq = EventSeq::new(*next_seq);
    *next_seq = next_seq.checked_add(1)?;
    events.push(build(seq));
    Some(())
}

pub(crate) fn build_valid_run_events(
    run: RunId,
    workflow: WorkflowDigest,
    ops: &[RecoveryStepOp],
    terminal: TerminalChoice,
) -> Option<Vec<JournalEvent>> {
    let mut events = Vec::new();
    let mut next_seq: u64 = 0;
    let mut next_step: u16 = 0;
    let mut next_slot: u16 = 0;
    let mut next_action: u16 = 1;

    push_event(&mut events, &mut next_seq, |seq| {
        JournalEvent::RunAccepted { run, seq, workflow }
    })?;

    for op in ops {
        match op {
            RecoveryStepOp::StepStarted => {
                let step = StepIdx::new(next_step);
                next_step = next_step.saturating_add(1);
                push_event(&mut events, &mut next_seq, |seq| {
                    JournalEvent::StepStarted {
                        run,
                        seq,
                        step,
                        attempt: 1,
                    }
                })?;
            }
            RecoveryStepOp::StepSucceeded => {
                let step = StepIdx::new(next_step.saturating_sub(1));
                let output = SlotIdx::new(next_slot);
                next_slot = next_slot.saturating_add(1);
                push_event(&mut events, &mut next_seq, |seq| {
                    JournalEvent::StepSucceeded {
                        run,
                        seq,
                        step,
                        output,
                    }
                })?;
            }
            RecoveryStepOp::StepFailed => {
                let step = StepIdx::new(next_step.saturating_sub(1));
                push_event(&mut events, &mut next_seq, |seq| {
                    JournalEvent::StepFailed {
                        run,
                        seq,
                        step,
                        attempt: 1,
                    }
                })?;
            }
            RecoveryStepOp::SlotNull => {
                let slot = SlotIdx::new(next_slot);
                next_slot = next_slot.saturating_add(1);
                let encoded = postcard::to_allocvec(&SlotValue::Null).ok()?;
                push_event(&mut events, &mut next_seq, |seq| {
                    JournalEvent::SlotWrittenEvent {
                        run,
                        seq,
                        slot,
                        value: Some(encoded),
                        extra: None,
                        attempt: 1,
                    }
                })?;
            }
            RecoveryStepOp::SlotBool(b) => {
                let slot = SlotIdx::new(next_slot);
                next_slot = next_slot.saturating_add(1);
                let encoded = postcard::to_allocvec(&SlotValue::Bool(*b)).ok()?;
                push_event(&mut events, &mut next_seq, |seq| {
                    JournalEvent::SlotWrittenEvent {
                        run,
                        seq,
                        slot,
                        value: Some(encoded),
                        extra: None,
                        attempt: 1,
                    }
                })?;
            }
            RecoveryStepOp::SlotI64(n) => {
                let slot = SlotIdx::new(next_slot);
                next_slot = next_slot.saturating_add(1);
                let encoded = postcard::to_allocvec(&SlotValue::I64(*n)).ok()?;
                push_event(&mut events, &mut next_seq, |seq| {
                    JournalEvent::SlotWrittenEvent {
                        run,
                        seq,
                        slot,
                        value: Some(encoded),
                        extra: None,
                        attempt: 1,
                    }
                })?;
            }
            RecoveryStepOp::ActionComplete => {
                let step = StepIdx::new(next_step.saturating_sub(1));
                let action = ActionId::new(next_action);
                next_action = next_action.saturating_add(1);
                push_event(&mut events, &mut next_seq, |seq| {
                    JournalEvent::ActionScheduled {
                        run,
                        seq,
                        step,
                        action,
                        attempt: 1,
                    }
                })?;
                push_event(&mut events, &mut next_seq, |seq| {
                    JournalEvent::ActionCompletedEvent {
                        run,
                        seq,
                        step,
                        action,
                        attempt: 1,
                    }
                })?;
            }
            RecoveryStepOp::ActionFail => {
                let step = StepIdx::new(next_step.saturating_sub(1));
                let action = ActionId::new(next_action);
                next_action = next_action.saturating_add(1);
                push_event(&mut events, &mut next_seq, |seq| {
                    JournalEvent::ActionScheduled {
                        run,
                        seq,
                        step,
                        action,
                        attempt: 1,
                    }
                })?;
                push_event(&mut events, &mut next_seq, |seq| {
                    JournalEvent::ActionFailedEvent {
                        run,
                        seq,
                        step,
                        action,
                        attempt: 1,
                    }
                })?;
            }
            RecoveryStepOp::WaitResolve => {
                let step = StepIdx::new(next_step.saturating_sub(1));
                push_event(&mut events, &mut next_seq, |seq| {
                    JournalEvent::WaitScheduledEvent {
                        run,
                        seq,
                        step,
                        attempt: 1,
                    }
                })?;
                push_event(&mut events, &mut next_seq, |seq| {
                    JournalEvent::WaitResolvedEvent {
                        run,
                        seq,
                        step,
                        attempt: 1,
                    }
                })?;
            }
        }
    }

    match terminal {
        TerminalChoice::None => {}
        TerminalChoice::Finished => {
            let result = SlotIdx::new(next_slot.saturating_sub(1));
            push_event(&mut events, &mut next_seq, |seq| {
                JournalEvent::RunFinished {
                    run,
                    seq,
                    result,
                    attempt: 1,
                }
            })?;
        }
        TerminalChoice::Cancelled => {
            push_event(&mut events, &mut next_seq, |seq| {
                JournalEvent::RunCancelled {
                    run,
                    seq,
                    attempt: 1,
                    reason: Some(String::from("proptest-cancel")),
                }
            })?;
        }
    }

    Some(events)
}