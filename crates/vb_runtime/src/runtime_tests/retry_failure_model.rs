use proptest::{prop_assert, prop_assert_eq};
use vb_core::frame::{CheckpointStepState, StepState};
use vb_core::workflow::{CompiledRetryPolicy, node};

type Case<T = ()> = Result<T, TestCaseError>;
const ACTION: ActionId = ActionId::new(0);

fn workflow(capacities: [u16; 2]) -> Case<vb_core::CompiledWorkflow> {
    let mut parts = action_then_finish_workflow()
        .ok_or_else(|| TestCaseError::fail("missing action template"))?
        .to_parts();
    let operation = |index, output, max_attempts| {
        let mut action = node(
            StepIdx::new(index),
            CompiledNodeKind::Do {
                action: ACTION,
                input: SlotIdx::ZERO,
            },
            Some(SlotIdx::new(output)),
            Some(StepIdx::new(output)),
        );
        action.retry = (max_attempts > 1).then_some(CompiledRetryPolicy {
            max_attempts,
            delay_ms: 0,
        });
        action
    };
    parts.nodes = Box::from([
        operation(0, 1, capacities[0]),
        operation(1, 2, capacities[1]),
        node(
            StepIdx::new(2),
            CompiledNodeKind::Finish {
                result: SlotIdx::new(2),
            },
            None,
            None,
        ),
    ]);
    parts.slot_count = 3;
    parts.step_names = Box::new(["first".into(), "second".into(), "finish".into()]);
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&postcard::to_allocvec(&parts)?).into());
    Ok(vb_core::CompiledWorkflow::try_from_parts(parts)?)
}

fn ticket(runtime: &Runtime, run: RunId, step: StepIdx) -> Case<ActionTicket> {
    let pending = runtime
        .lookup_pending_action_ticket(run, u64::from(step.get()))
        .ok_or_else(|| TestCaseError::fail("no pending action"))?;
    let state = runtime.inspect_run_state(run)?;
    prop_assert_eq!(state.frame.step_state(step)?, StepState::Running);
    prop_assert_eq!(state.frame.pc(), step);
    prop_assert_eq!(
        state.action_attempts.get(step.as_usize()),
        Some(&pending.attempt)
    );
    prop_assert_eq!(
        (pending.run, pending.step, pending.action),
        (run, step, ACTION)
    );
    prop_assert!(vb_core::action::action_ticket_has_valid_key(pending));
    Ok(pending)
}

fn output(slot: u16) -> ActionOutputReady {
    let value = SlotValue::I64(11);
    ActionOutputReady {
        output_slot: SlotIdx::new(slot),
        value,
        taint: Taint::Clean,
        encoded_len: encoded_len(&value),
    }
}

fn number(text: &str) -> Case<u16> {
    text.parse()
        .map_err(|_| TestCaseError::fail(format!("invalid number {text}")))
}

fn replay(row: &str) -> Case<([u16; 2], u16, u16, u16, &str)> {
    let fields: Vec<_> = row.split('|').collect();
    let &[
        left,
        right,
        id,
        address,
        ordinal,
        operation,
        pc,
        after,
        status,
        failures,
        writes,
        trace,
    ] = fields.as_slice()
    else {
        return Err(TestCaseError::fail(format!("invalid retry row {row}")));
    };
    let (id, address, ordinal) = (number(id)?, number(address)?, number(ordinal)?);
    let capacities = [number(left)?, number(right)?];
    prop_assert!((1..=2).contains(&id) && (1..=2).contains(&address));
    prop_assert!(capacities.iter().all(|n| (1..=3).contains(n)));
    let capacity = if address == 1 {
        capacities[0]
    } else {
        capacities[1]
    };
    prop_assert!((1..=capacity).contains(&ordinal));
    let run = RunId::new(u64::from(id));
    let step = StepIdx::new(address.saturating_sub(1));
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig {
            trace_capacity: 64,
            ..runtime_config()
        },
        journal.clone(),
    )?;
    let contract = ActionContract {
        required_capabilities: Box::default(),
        ..action_contract(ACTION, 1, 3)
    };
    runtime.submit_direct_with_inputs_grants_and_contracts(
        run,
        workflow(capacities)?,
        Box::from([(SlotIdx::ZERO, SlotValue::I64(42))]),
        CapabilitySet::empty(),
        Box::from([contract]),
    )?;
    prop_assert!(runtime.tick_all()?);
    if address == 2 {
        let first = ticket(&runtime, run, StepIdx::ZERO)?;
        runtime.complete_action_with_output(first, output(1))?;
        prop_assert!(runtime.tick_all()?);
    }
    let first = ticket(&runtime, run, step)?;
    prop_assert_eq!((first.attempt, first.capacity), (1, capacity));
    let mut old = first;
    for attempt in 2..=ordinal {
        runtime.fail_action(old, ActionFailureCode::Timeout.into())?;
        prop_assert!(runtime.tick_all()?);
        old = ticket(&runtime, run, step)?;
        prop_assert_eq!((old.attempt, old.capacity), (attempt, capacity));
    }
    let prefix = journal.snapshot()?;
    let prior_trace = runtime.list_events(run)?;
    let code = match operation {
        "Retryable" => Some(ActionFailureCode::Timeout),
        "NonRetryable" => Some(ActionFailureCode::Rejected),
        "StaleCompletion" => None,
        _ => return Err(TestCaseError::fail(format!("unknown operation {row}"))),
    };
    if let Some(code) = code {
        runtime.fail_action(old, code.into())?;
        let queued = journal.snapshot()?;
        prop_assert_eq!(queued, &prefix[..]);
        prop_assert!(runtime.tick_all()?);
    } else {
        prop_assert!(ordinal > 1);
        let before = runtime.inspect_run_state(run)?.clone();
        let counters = runtime.counters_snapshot();
        prop_assert_eq!(
            runtime.complete_action_from_ipc(first, output(address)),
            Err(RuntimeError::StaleAttempt {
                incoming: 1,
                current: ordinal
            })
        );
        prop_assert_eq!(runtime.inspect_run_state(run)?, &before);
        prop_assert_eq!(runtime.counters_snapshot(), counters);
        prop_assert!(runtime.is_pending_action_ticket(old));
    }
    let shard = runtime
        .shards
        .first()
        .ok_or_else(|| TestCaseError::fail("missing shard"))?;
    prop_assert_eq!(shard.status().command_queue_depth, 0);
    let counters = runtime.counters_snapshot();
    prop_assert_eq!(
        (
            counters.runs_submitted,
            counters.runs_failed,
            counters.runs_completed
        ),
        (1, u64::from(number(failures)?), 0)
    );
    let events = journal.snapshot()?;
    let history = runtime.list_events(run)?;
    let delta = events
        .strip_prefix(prefix.as_slice())
        .ok_or_else(|| TestCaseError::fail("journal prefix changed"))?;
    let trace_delta = history
        .strip_prefix(prior_trace.as_slice())
        .ok_or_else(|| TestCaseError::fail("trace prefix changed"))?;
    let expected_pc = StepIdx::new(
        number(pc)?
            .checked_sub(1)
            .ok_or_else(|| TestCaseError::fail("zero pc"))?,
    );
    let expected_attempt = number(after)?;
    let failed = RuntimeJournalEvent::ActionFailed {
        run,
        step,
        action: ACTION,
        attempt: ordinal,
    };
    match (status, writes, trace, code) {
        ("Resumable", "None", "None", None) => {
            prop_assert!(delta.is_empty() && trace_delta.is_empty());
            prop_assert_eq!(
                ticket(&runtime, run, expected_pc)?.attempt,
                expected_attempt
            );
        }
        (
            "Resumable",
            "ActionFailed,StepStarted,ActionScheduledTicket",
            "ActionFailed,StepStarted,ActionScheduled",
            Some(code),
        ) => {
            let next = ticket(&runtime, run, expected_pc)?;
            prop_assert_eq!(next.attempt, expected_attempt);
            prop_assert!(next.fencing_token > old.fencing_token);
            prop_assert_eq!(
                next,
                ActionTicket {
                    attempt: expected_attempt,
                    fencing_token: next.fencing_token,
                    ..old
                }
            );
            let [
                failure,
                started,
                RuntimeJournalEvent::ActionScheduledTicket {
                    ticket,
                    input,
                    output,
                    action_abi_digest,
                },
            ] = delta
            else {
                return Err(TestCaseError::fail(format!("wrong retry batch {delta:?}")));
            };
            prop_assert_eq!(failure, &failed);
            prop_assert_eq!(
                started,
                &RuntimeJournalEvent::StepStarted {
                    run,
                    step,
                    attempt: old.run_attempt
                }
            );
            prop_assert_eq!(
                (*ticket, *input, *output),
                (next, SlotIdx::ZERO, SlotIdx::new(address))
            );
            let Some(RuntimeJournalEvent::ActionScheduledTicket {
                action_abi_digest: prior,
                ..
            }) = prefix.last()
            else {
                return Err(TestCaseError::fail("no original schedule"));
            };
            prop_assert_eq!(action_abi_digest, prior);
            prop_assert_eq!(
                trace_delta,
                &[
                    TraceEvent::ActionFailed { run, step, code },
                    TraceEvent::StepStarted { run, step },
                    TraceEvent::ActionScheduled { run, step }
                ]
            );
        }
        (
            "Absent",
            "ActionFailed,RunFailed,RetryCheckpoint",
            "ActionFailed,RunFailed",
            Some(code),
        ) => {
            prop_assert!(shard.terminal_runs_contains(run));
            prop_assert!(
                shard.run_state_get(run).is_none() && shard.pending_action_get(run).is_none()
            );
            let [
                failure,
                terminal,
                RuntimeJournalEvent::RetryCheckpoint {
                    run: owner,
                    step: target,
                    attempt,
                    payload_digest,
                    payload,
                },
            ] = delta
            else {
                return Err(TestCaseError::fail(format!(
                    "wrong terminal batch {delta:?}"
                )));
            };
            prop_assert_eq!(failure, &failed);
            prop_assert_eq!(
                terminal,
                &RuntimeJournalEvent::RunFailed {
                    run,
                    attempt: old.run_attempt
                }
            );
            prop_assert_eq!((*owner, *target, *attempt), (run, step, 2));
            prop_assert_eq!(*payload_digest, *blake3::hash(payload).as_bytes());
            let checkpoint = crate::run_checkpoint::decode_checkpoint_payload(payload)?;
            prop_assert_eq!(
                (
                    checkpoint.run_id,
                    checkpoint.retry_step,
                    checkpoint.run_attempt.get()
                ),
                (run, step, *attempt)
            );
            prop_assert_eq!(checkpoint.frame.pc, expected_pc);
            prop_assert_eq!(
                checkpoint.frame.states.get(step.as_usize()),
                Some(&CheckpointStepState::Pending)
            );
            prop_assert_eq!(
                checkpoint.action_attempts.get(step.as_usize()),
                Some(&expected_attempt)
            );
            prop_assert_eq!(
                checkpoint.prior_seq.checked_add(2),
                Some(u64::try_from(events.len())?)
            );
            prop_assert_eq!(
                trace_delta,
                &[
                    TraceEvent::ActionFailed { run, step, code },
                    TraceEvent::RunFailed { run }
                ]
            );
        }
        _ => {
            return Err(TestCaseError::fail(format!(
                "unsupported retry outcome {row}"
            )));
        }
    }
    prop_assert_eq!(
        shard.runtime_state_get(run),
        (status == "Resumable").then_some(RuntimeState::Resumable)
    );
    Ok((capacities, id, address, ordinal, operation))
}

#[test]
fn retry_failure_model_replays_tlc_decisions() -> Case {
    let mut seen = std::collections::BTreeSet::new();
    for row in include_str!("../../tests/fixtures/retry_failure.txt").lines() {
        prop_assert!(seen.insert(replay(row)?), "duplicate retry input {}", row);
    }
    for (limit, runs) in [(2, 2), (3, 1)] {
        for left in [1, limit] {
            for right in [1, limit] {
                for run in 1..=runs {
                    for (step, capacity) in [(1, left), (2, right)] {
                        for attempt in 1..=capacity {
                            for operation in ["Retryable", "NonRetryable", "StaleCompletion"] {
                                if operation != "StaleCompletion" || attempt > 1 {
                                    prop_assert!(seen.contains(&(
                                        [left, right],
                                        run,
                                        step,
                                        attempt,
                                        operation
                                    )));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    prop_assert_eq!(seen.len(), 92);
    Ok(())
}
