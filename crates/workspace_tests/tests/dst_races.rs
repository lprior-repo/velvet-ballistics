#![forbid(unsafe_code)]

#[path = "../src/bin/dst/clock/driver.rs"]
pub mod driver;
#[path = "dst_races/multi.rs"]
mod multi;
#[path = "dst_races/network.rs"]
mod network;
use driver::{Clock, Decision, Driver};
use std::{num::NonZeroUsize, sync::Arc};
use vb_core::action::{
    ActionContract, ActionName, ActionOutputReady, Idempotency, RetrySafety, SideEffect,
};
use vb_core::capability::CapabilitySet;
use vb_core::workflow::{CompiledNodeKind, ResourceContract, WorkflowParts, node};
use vb_core::{
    ActionId, CompiledInputConstraint, CompiledInputSlot, CompiledWorkflow, InputSlotKind, RunId,
    RuntimePolicy, SlotIdx, SlotValue, StepIdx, Taint, WorkflowDigest,
};
use vb_core::{ActionTicket, AggregateResourceUsage};
use vb_runtime::{
    RuntimeError,
    journal::{RuntimeJournalEvent as J, VolatileRuntimeJournal},
    runtime::Runtime,
    shard::ShardConfig,
    trace::TraceEvent as T,
};
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

#[track_caller]
fn compare<T: PartialEq + std::fmt::Debug>(actual: T, expected: T) -> Result {
    if actual != expected {
        return Err(format!(
            "{} expected {expected:?}, got {actual:?}",
            std::panic::Location::caller()
        )
        .into());
    }
    Ok(())
}

fn workflow() -> Result<CompiledWorkflow> {
    let action = node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    let finish = node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(1),
        },
        None,
        None,
    );
    Ok(CompiledWorkflow::try_from_parts(WorkflowParts {
        name: Box::from("race"),
        digest: WorkflowDigest::from_bytes([5; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        entry: StepIdx::ZERO,
        nodes: Box::from([action, finish]),
        slot_count: 2,
        symbols_count: 0,
        constants: Box::new([]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        step_names: Box::new([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([CompiledInputSlot {
            slot: SlotIdx::ZERO,
            kind: InputSlotKind::Any,
            constraint: CompiledInputConstraint::required(),
        }]),
    })?)
}
fn contract() -> Result<ActionContract> {
    Ok(ActionContract {
        id: ActionId::new(0),
        name: ActionName::new("pending")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    })
}

fn enqueue(r: &mut Runtime, ticket: ActionTicket, cancel: bool) -> vb_runtime::RuntimeResult<()> {
    if cancel {
        r.cancel_run(ticket.run)
    } else {
        r.complete_action_with_output(
            ticket,
            ActionOutputReady {
                output_slot: SlotIdx::new(1),
                value: SlotValue::I64(7),
                taint: Taint::Clean,
                encoded_len: 2,
            },
        )
    }
}

fn consequences(ticket: ActionTicket, cancelled: bool, abi: WorkflowDigest) -> (Vec<J>, Vec<T>) {
    let run = ticket.run;
    if cancelled {
        return (
            vec![
                J::ActionAbandoned { ticket },
                J::RunCancelled {
                    run,
                    reason: None,
                    attempt: 1,
                },
            ],
            vec![T::RunCancelled { run }],
        );
    }
    let value = vec![2u8, 14]; // Postcard I64(7)
    let slot = SlotIdx::new(1);
    let step = StepIdx::new(1);
    (
        vec![
            J::ActionCompletedEnvelope {
                ticket,
                output: slot,
                value: value.clone(),
                encoded_len: 2,
                taint: Taint::Clean,
                value_digest: *blake3::hash(&value).as_bytes(),
                action_abi_digest: abi,
            },
            J::StepStarted {
                run,
                step,
                attempt: 1,
            },
            J::StepSucceeded {
                run,
                step,
                output: SlotIdx::ZERO,
                attempt: 1,
            },
            J::RunFinished {
                run,
                result: slot,
                attempt: 1,
            },
        ],
        vec![
            T::SlotWritten { run, slot, value },
            T::ActionCompleted {
                run,
                step: StepIdx::ZERO,
            },
            T::StepStarted { run, step },
            T::RunFinished { run },
        ],
    )
}

fn check_retired(r: &Runtime, run: RunId, cancelled: bool, depth: usize) -> Result {
    let state = r.shard_status(0)?;
    compare(
        (
            state.command_queue_depth,
            state.active_runs,
            state.trace_dropped,
        ),
        (depth, 0, 0),
    )?;
    compare(state.active_usage, AggregateResourceUsage::default())?;
    compare(r.global_cost_usage(), 0)?;
    compare(r.lookup_pending_action_ticket(run, 0), None)?;
    compare(r.list_active_runs(4, None).len(), 0)?;
    let c = r.counters_snapshot();
    let counts = (
        c.runs_submitted,
        c.runs_completed,
        c.runs_failed,
        c.steps_executed,
    );
    compare(
        counts,
        if cancelled {
            (1, 0, 1, 0)
        } else {
            (1, 1, 0, 2)
        },
    )
}

fn submit(
    j: &Arc<VolatileRuntimeJournal>,
    run: RunId,
) -> Result<(Runtime, ActionTicket, WorkflowDigest)> {
    let config = ShardConfig {
        command_queue_capacity: 8,
        trace_capacity: 64,
        max_active_runs: 4,
        policy: RuntimePolicy::Relaxed,
        ..ShardConfig::default()
    };
    let mut r = Runtime::new(NonZeroUsize::MIN, config, j.clone())?;
    let binding = contract()?;
    let abi =
        WorkflowDigest::from_bytes(*blake3::hash(&postcard::to_allocvec(&binding)?).as_bytes());
    r.submit_direct_with_inputs_grants_and_contracts(
        run,
        workflow()?,
        Box::new([(SlotIdx::ZERO, SlotValue::I64(5))]),
        CapabilitySet::empty(),
        Box::new([binding]),
    )?;
    compare(r.tick_all(), Ok(true))?;
    let ticket = r
        .lookup_pending_action_ticket(run, 0)
        .ok_or("no pending ticket")?;
    compare(
        (
            ticket.run,
            ticket.step,
            ticket.action,
            ticket.run_attempt,
            ticket.attempt,
            ticket.fencing_token,
        ),
        (run, StepIdx::ZERO, ActionId::new(0), 1, 1, 1),
    )?;
    let prefix = j.snapshot()?;
    compare(
        prefix.last(),
        Some(&J::ActionScheduledTicket {
            ticket,
            input: SlotIdx::ZERO,
            output: SlotIdx::new(1),
            action_abi_digest: abi,
        }),
    )?;
    compare(
        r.drain_trace(),
        vec![
            T::RunSubmitted { run },
            T::StepStarted {
                run,
                step: StepIdx::ZERO,
            },
            T::ActionScheduled {
                run,
                step: StepIdx::ZERO,
            },
        ],
    )?;
    Ok((r, ticket, abi))
}

enum Delivery {
    Cancel,
    Complete,
    Tick,
}

fn deliveries(
    cancel_first: bool,
    second_at: u64,
    last_tick: u64,
) -> std::result::Result<Vec<Decision<Delivery>>, driver::Error> {
    if last_tick > 4 {
        return Err(driver::Error::Exhausted);
    }
    let mut driver = Driver::new(Clock::new(None));
    for now in 0..=last_tick {
        driver.schedule(now, 2, Delivery::Tick)?;
    }
    let (first, second) = if cancel_first {
        (Delivery::Cancel, Delivery::Complete)
    } else {
        (Delivery::Complete, Delivery::Cancel)
    };
    driver.schedule(second_at, 1, second)?;
    driver.schedule(0, 0, first)?;
    let mut decisions = Vec::new();
    driver.run(7, |_, row| {
        decisions.push(row);
        Ok(())
    })?;
    Ok(decisions)
}

fn race(cancel_first: bool, second_at: u8) -> Result<Vec<u8>> {
    let second_at = u64::from(second_at);
    let run = RunId::new(73);
    let j = Arc::new(VolatileRuntimeJournal::new());
    let (mut r, ticket, abi) = submit(&j, run)?;
    let prefix = j.snapshot()?;
    let (suffix, first_trace) = consequences(ticket, cancel_first, abi);
    let mut expected = prefix.clone();
    expected.extend(suffix);
    let second_tick = second_at.max(1);
    // A completion already behind a cancellation retains its FIFO slot. A
    // completion delivered after cancellation must not acquire one at all.
    let late_completion = cancel_first && second_at > 0;
    let last_tick = second_tick.checked_add(1).ok_or("logical time overflow")?;
    let mut ticks = 0..=last_tick;
    let schedule = deliveries(cancel_first, second_at, last_tick)
        .map_err(|e| format!("schedule failed {e:?}"))?;
    for row in schedule {
        let now = row.clock.elapsed();
        match row.event {
            Delivery::Cancel | Delivery::Complete => {
                let result = enqueue(&mut r, ticket, matches!(row.event, Delivery::Cancel));
                if late_completion && now == second_at {
                    compare(result, Err(RuntimeError::RunNotFound))?;
                    check_retired(&r, run, true, 0)?;
                    compare(&j.snapshot()?, &expected)?;
                    compare(r.drain_trace(), vec![])?;
                } else {
                    result?;
                }
                continue;
            }
            Delivery::Tick => compare(Some(now), ticks.next())?,
        }
        let depth = usize::from(now == 0).saturating_add(usize::from(
            !late_completion && now >= second_at && now <= second_tick,
        ));
        compare(r.shard_status(0)?.command_queue_depth, depth)?;
        if now == 0 {
            compare(&j.snapshot()?, &prefix)?;
            compare(r.lookup_pending_action_ticket(run, 0), Some(ticket))?;
            compare(r.shard_status(0)?.active_runs, 1)?;
        } else {
            check_retired(&r, run, cancel_first, depth)?;
        }
        let expected_tick = if now == second_tick && cancel_first && second_at == 0 {
            Err(RuntimeError::RunNotFound)
        } else {
            Ok(true)
        };
        compare(r.tick_all(), expected_tick).map_err(|e| format!("tick {now} {e}"))?;
        compare(&j.snapshot()?, &expected).map_err(|e| format!("tick {now} {e}"))?;
        let trace = r.drain_trace();
        if now == 0 {
            compare(&trace, &first_trace)?;
        } else {
            compare(trace, vec![])?;
        }
        check_retired(
            &r,
            run,
            cancel_first,
            usize::from(now == 0 && second_at == 0),
        )?;
    }
    compare(ticks.next(), None)?;
    let observed = j.snapshot()?;
    Ok(postcard::to_allocvec(
        observed.get(prefix.len()..).ok_or("journal shrank")?,
    )?)
}

#[test]
fn cancellation_and_completion_obey_fifo_at_each_delivery_tick() -> Result {
    for cancel_first in [true, false] {
        let mut baseline = None;
        for delay in [0, 1, 3] {
            for repeat in 0..2 {
                let context =
                    format!("cancel_first={cancel_first} second_at={delay} repeat={repeat}");
                let actual = race(cancel_first, delay).map_err(|e| format!("{context} {e}"))?;
                if let Some(expected) = &baseline {
                    compare(&actual, expected).map_err(|e| format!("{context} {e}"))?;
                } else {
                    baseline = Some(actual);
                }
            }
        }
    }
    Ok(())
}
