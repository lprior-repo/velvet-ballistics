use std::sync::Arc;

use vb_core::capability::CapabilitySet;
use vb_core::ids::{ConstIdx, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::policy::RuntimePolicy;
use vb_core::value::ConstValue;
use vb_core::workflow::{CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts};
use vb_storage::{FjallJournal, JournalWriterQueue, StorageLimits};

use crate::engine::types::{EvidenceCollector, EvidenceEvent, RuntimeSignal};
use crate::journal::QueuedStorageRuntimeJournal;
use crate::shard::types::{RuntimeState, Shard, ShardCommand, ShardConfig, RunState};

fn chain_workflow(steps: u16) -> Option<CompiledWorkflow> {
    let mut nodes = Vec::new();
    for index in 0..steps {
        nodes.push(vb_core::workflow::node(
            StepIdx::new(index),
            CompiledNodeKind::SetConst {
                value: ConstIdx::new(0),
            },
            Some(SlotIdx::ZERO),
            Some(StepIdx::new(index + 1)),
        ));
    }
    nodes.push(vb_core::workflow::node(
        StepIdx::new(steps),
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    ));
    let mut parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("tick_row_chain"),
        digest: WorkflowDigest::from_bytes([0; 32]),
        nodes: nodes.into_boxed_slice(),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(0)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    // The artifact digest must be the hash of the parts with a zeroed digest.
    let canonical = postcard::to_allocvec(&parts).ok()?;
    parts.digest = WorkflowDigest::from_bytes(*blake3::hash(&canonical).as_bytes());
    CompiledWorkflow::try_from_parts(parts).ok()
}

/// A shard whose journal is a real queued journal with `queue_capacity` event slots.
fn journaled_shard(
    dir: &std::path::Path,
    queue_capacity: usize,
) -> Result<(Shard, Arc<FjallJournal>, Arc<JournalWriterQueue>), String> {
    let journal = Arc::new(FjallJournal::open(dir, None).map_err(|error| error.to_string())?);
    let queue = Arc::new(
        JournalWriterQueue::new(queue_capacity, 64, StorageLimits::DEFAULT)
            .map_err(|error| error.to_string())?,
    );
    let shared = QueuedStorageRuntimeJournal::shared_journaled(
        Arc::clone(&journal),
        Arc::clone(&queue),
    );
    let config = ShardConfig {
        step_budget_per_tick: 4000,
        policy: RuntimePolicy::Journaled,
        ..super::small_config()
    };
    let shard = Shard::new_with_journal(config, shared).map_err(|error| error.to_string())?;
    Ok((shard, journal, queue))
}

fn submit_chain(
    shard: &mut Shard,
    journal: &FjallJournal,
    run: RunId,
    steps: u16,
) -> Result<(), String> {
    let workflow = chain_workflow(steps).ok_or("chain workflow must compile")?;
    vb_storage::submit_artifact_with_contracts(
        journal,
        &workflow,
        RuntimePolicy::Journaled,
        &[],
    )
    .map_err(|error| error.to_string())?;
    shard
        .enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow,
            caps: CapabilitySet::empty(),
            action_contracts: Box::from([]),
            inputs: Box::from([]),
        })
        .map_err(|error| error.to_string())
}

/// Regression: 1100 steps write 3300 evidence rows, above the 3072-row evidence buffer,
/// and the journal queue holds only 64 events. Before the fix one tick overflowed the
/// evidence buffer or the queue and failed the run. After the fix the run finishes.
#[test]
fn long_healthy_run_finishes_when_the_tick_is_bounded_by_the_journal_queue() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|error| error.to_string())?;
    let (mut shard, journal, queue) = journaled_shard(dir.path(), 64)?;
    let run = RunId::new(9101);
    submit_chain(&mut shard, &journal, run, 1100)?;
    for _ in 0..4000 {
        queue
            .drain_all(&journal)
            .map_err(|error| error.to_string())?;
        shard.tick().map_err(|error| error.to_string())?;
        match shard.runtime_state_get(run) {
            None => return Ok(()),
            Some(RuntimeState::Failed) => return Err("healthy run was failed".into()),
            Some(_) => {}
        }
    }
    Err("run did not finish within the tick budget".into())
}

fn chain_run_state(run: RunId, steps: u16) -> Result<RunState, String> {
    let workflow = chain_workflow(steps).ok_or("chain workflow must compile")?;
    crate::shard::helpers::make_run_state(workflow, run).ok_or_else(|| "run state".to_owned())
}

/// Drives the chain tick by tick through the production `drive_state`, resuming from a
/// copy of the state at every tick boundary. Returns every evidence row in order, the
/// final value and the number of ticks used.
fn drive_chain_by_ticks(
    shard: &Shard,
    run: RunId,
    steps: u16,
) -> Result<(Vec<EvidenceEvent>, RuntimeSignal, usize), String> {
    let mut state = chain_run_state(run, steps)?;
    let mut events = Vec::new();
    for tick in 1..=10_000_usize {
        let mut resumed = state.clone();
        let mut evidence = EvidenceCollector::new();
        let signal = shard
            .drive_state(run, &mut resumed, 4000, &mut evidence)
            .map_err(|error| error.to_string())?;
        events.extend(evidence.drain());
        match signal {
            RuntimeSignal::StepBudgetExhausted => state = resumed,
            RuntimeSignal::Finished(_) => return Ok((events, signal, tick)),
            other => return Err(format!("unexpected tick signal {other:?}")),
        }
    }
    Err("chain did not finish".into())
}

/// A run driven with a small journal room journals the same evidence rows, in the same
/// order and with the same result, as a run driven with a large room.
#[test]
fn bounded_room_ticks_journal_the_same_events_as_one_large_tick() -> Result<(), String> {
    let large_dir = tempfile::tempdir().map_err(|error| error.to_string())?;
    let small_dir = tempfile::tempdir().map_err(|error| error.to_string())?;
    let (large, _large_journal, _large_queue) = journaled_shard(large_dir.path(), 4096)?;
    let (small, _small_journal, _small_queue) = journaled_shard(small_dir.path(), 64)?;
    let run = RunId::new(9102);
    let (large_events, large_signal, large_ticks) = drive_chain_by_ticks(&large, run, 300)?;
    let (small_events, small_signal, small_ticks) = drive_chain_by_ticks(&small, run, 300)?;
    if small_ticks <= large_ticks {
        return Err(format!(
            "small room must split the tick: {small_ticks} vs {large_ticks}"
        ));
    }
    if large_events != small_events {
        return Err("bounded-room evidence differs from the large-room evidence".into());
    }
    if large_signal != small_signal {
        return Err("bounded-room result differs from the large-room result".into());
    }
    Ok(())
}

/// A queue too small for one drive unit can never admit the run. The tick fails that run
/// with an error instead of looping on StepBudgetExhausted forever.
#[test]
fn queue_too_small_for_one_unit_fails_the_run_not_the_tick() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|error| error.to_string())?;
    let (shard, _journal, _queue) = journaled_shard(dir.path(), 4)?;
    let run = RunId::new(9103);
    let mut state = chain_run_state(run, 10)?;
    let mut evidence = EvidenceCollector::new();
    match shard.drive_state(run, &mut state, 4000, &mut evidence) {
        Err(_) => Ok(()),
        Ok(signal) => Err(format!("expected a refused run, got {signal:?}")),
    }
}

/// A full queue stalls the run without losing it. While the room is below one drive unit,
/// a tick appends nothing and leaves the run unfailed. After a flush the same run finishes.
#[test]
fn full_queue_stalls_the_run_until_a_flush_then_it_finishes() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|error| error.to_string())?;
    let (mut shard, journal, queue) = journaled_shard(dir.path(), 64)?;
    let run = RunId::new(9104);
    submit_chain(&mut shard, &journal, run, 200)?;
    let unit = {
        use crate::engine::drive::loop_step::tick_rows::{ROWS_PER_UNIT, TRAILER_ROWS};
        ROWS_PER_UNIT + TRAILER_ROWS
    };
    let room = |queue: &JournalWriterQueue| queue.free_event_room().map_err(|e| e.to_string());
    let mut filled = false;
    for _ in 0..1000 {
        shard.tick().map_err(|error| error.to_string())?;
        if room(&queue)? < unit {
            filled = true;
            break;
        }
    }
    if !filled {
        return Err("the queue never ran short of room".into());
    }
    let stalled_room = room(&queue)?;
    for _ in 0..5 {
        shard.tick().map_err(|error| error.to_string())?;
        if room(&queue)? != stalled_room {
            return Err("a tick appended to a queue with no room for one unit".into());
        }
        if shard.runtime_state_get(run) == Some(RuntimeState::Failed) {
            return Err("a full queue failed the run".into());
        }
    }
    queue
        .drain_all(&journal)
        .map_err(|error| error.to_string())?;
    for _ in 0..4000 {
        queue
            .drain_all(&journal)
            .map_err(|error| error.to_string())?;
        shard.tick().map_err(|error| error.to_string())?;
        match shard.runtime_state_get(run) {
            None => return Ok(()),
            Some(RuntimeState::Failed) => return Err("run failed after the flush".into()),
            Some(_) => {}
        }
    }
    Err("run did not finish after the flush".into())
}

/// Moves a live run to the row `held` of its history, as if it had run that long.
fn age_run(
    shard: &mut Shard,
    journal: &FjallJournal,
    queue: &JournalWriterQueue,
    run: RunId,
    held: u64,
) -> Result<(), String> {
    queue.drain_all(journal).map_err(|error| error.to_string())?;
    journal
        .insert_event_unchecked(&vb_storage::JournalEvent::StepStarted {
            run,
            seq: vb_storage::EventSeq::new(held - 1),
            step: StepIdx::ZERO,
            attempt: 1,
        })
        .map_err(|error| error.to_string())?;
    shard
        .seed_journal_sequence(run, vb_storage::EventSeq::new(held))
        .map_err(|error| error.to_string())
}

fn stored_row(journal: &FjallJournal, run: RunId, seq: u64) -> Result<bool, String> {
    journal
        .get_event_bytes(run, vb_storage::EventSeq::new(seq))
        .map(|row| row.is_some())
        .map_err(|error| error.to_string())
}

/// The rows of one queue of 64, the rows around a drive and those of the ending.
const HISTORY_RESERVE: u64 = 64 + 16 + 4;

/// Regression: a run went on until its history was longer than a start reads. The next
/// start then set it aside for good, or was refused altogether.
#[test]
fn a_run_ends_before_its_history_is_longer_than_a_start_reads() -> Result<(), String> {
    let last_served = vb_storage::MAX_RUN_EVENTS - HISTORY_RESERVE;
    for (held, by_command, ends_at_once) in [
        (last_served, false, false),
        (last_served + 1, false, true),
        (last_served + 1, true, true),
        (vb_storage::MAX_RUN_EVENTS - 4, false, true),
    ] {
        let case = format!("{held} rows, command {by_command}");
        let dir = tempfile::tempdir().map_err(|error| error.to_string())?;
        let (mut shard, journal, queue) = journaled_shard(dir.path(), 64)?;
        let (long, short) = (RunId::new(9105), RunId::new(9106));
        submit_chain(&mut shard, &journal, long, 1100)?;
        shard.tick().map_err(|error| error.to_string())?;
        age_run(&mut shard, &journal, &queue, long, held)?;
        if by_command {
            shard
                .enqueue(ShardCommand::Resume { run: long })
                .map_err(|error| error.to_string())?;
            // The command meets a run that is over, as after any other ending.
            let _refused = shard.tick();
        } else {
            shard.tick().map_err(|error| format!("{case}: {error}"))?;
        }
        if shard.run_state_contains(long) == ends_at_once {
            return Err(format!("{case}: over at once must be {ends_at_once}"));
        }
        submit_chain(&mut shard, &journal, short, 20)?;
        for _ in 0..200 {
            queue
                .drain_all(&journal)
                .map_err(|error| format!("{case}: {error}"))?;
            shard.tick().map_err(|error| format!("{case}: {error}"))?;
        }
        if shard.run_state_contains(long) || shard.run_state_contains(short) {
            return Err(format!("{case}: a run is still live"));
        }
        if ends_at_once != (stored_row(&journal, long, held)? && !stored_row(&journal, long, held + 1)?)
        {
            return Err(format!("{case}: the run must end with one row"));
        }
        let withheld = shard.retry_withheld(long);
        if withheld != Some(crate::shard::RetryWithheld::HistoryFull) {
            return Err(format!("{case}: a retry is offered: {withheld:?}"));
        }
        if stored_row(&journal, long, vb_storage::MAX_RUN_EVENTS)? {
            return Err(format!("{case}: the history is too long to be read"));
        }
    }
    Ok(())
}

/// The `Serve` rows of specs/tla/JournalHistory.tla through the production decision.
#[test]
fn history_room_replays_every_tlc_row() -> Result<(), String> {
    let fixture = include_str!("../../../../vb_storage/tests/fixtures/journal_history.txt");
    let mut seen = 0;
    for row in fixture.lines().filter(|row| row.starts_with("Serve|")) {
        let fields: Vec<&str> = row.split('|').collect();
        let [_, held, served] = fields.as_slice() else {
            return Err(format!("malformed row: {row}"));
        };
        let held = held.parse::<u64>().map_err(|error| error.to_string())?;
        let decision = crate::shard::history_room::may_serve(held, 2, 2, 6);
        if decision != (*served == "yes") {
            return Err(format!("production says {decision}: {row}"));
        }
        seen += 1;
    }
    if seen == 5 { Ok(()) } else { Err(format!("{seen} rows")) }
}

/// A chain whose step before the last one waits, so that its tick writes trailer rows.
fn waiting_chain(steps: u16) -> Option<CompiledWorkflow> {
    let mut parts = chain_workflow(steps)?.to_parts();
    parts.constants = Box::from([ConstValue::I64(1)]);
    let last = parts.nodes.get_mut(usize::from(steps) - 1)?;
    last.kind = CompiledNodeKind::WaitUntil {
        deadline_slot: SlotIdx::ZERO,
    };
    last.output = None.into();
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    let canonical = postcard::to_allocvec(&parts).ok()?;
    parts.digest = WorkflowDigest::from_bytes(*blake3::hash(&canonical).as_bytes());
    CompiledWorkflow::try_from_parts(parts).ok()
}

/// The end of a run on a queue of `capacity`, which is written out before every tick.
fn end_on_queue(capacity: usize, workflow: CompiledWorkflow) -> Result<RunEnd, String> {
    let dir = tempfile::tempdir().map_err(|error| error.to_string())?;
    let (mut shard, journal, queue) = journaled_shard(dir.path(), capacity)?;
    let run = RunId::new(9107);
    vb_storage::submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Journaled, &[])
        .map_err(|error| error.to_string())?;
    shard
        .enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow,
            caps: CapabilitySet::empty(),
            action_contracts: Box::from([]),
            inputs: Box::from([]),
        })
        .map_err(|error| error.to_string())?;
    for _ in 0..2_000 {
        queue.drain_all(&journal).map_err(|error| error.to_string())?;
        shard.tick().map_err(|error| format!("queue of {capacity}: {error}"))?;
        if shard.command_queue.is_empty() && !shard.run_state_contains(run) {
            break;
        }
        if shard.next_pending_run().is_none() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    queue.drain_all(&journal).map_err(|error| error.to_string())?;
    let rows = journal.events_for_run_full(run).map_err(|error| error.to_string())?;
    let ended = rows.iter().rev().find_map(|row| match row {
        vb_storage::JournalEvent::RunFinished { .. } => Some(RunEnd::Finished),
        vb_storage::JournalEvent::RunFailedEvent { .. } => Some(RunEnd::Failed),
        _ => None,
    });
    ended.ok_or_else(|| format!("queue of {capacity}: the run did not end: {rows:?}"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunEnd {
    Finished,
    Failed,
}

/// One unit and its trailer rows is the smallest queue that serves a run. With one place
/// less no step can ever fit, and that run fails while the shard goes on.
#[test]
fn a_queue_serves_a_run_from_one_unit_and_its_trailer_on() -> Result<(), String> {
    use crate::engine::drive::loop_step::tick_rows::{ROWS_PER_UNIT, TRAILER_ROWS};
    let smallest = ROWS_PER_UNIT + TRAILER_ROWS;
    for (capacity, wanted) in [
        (smallest - 1, RunEnd::Failed),
        (smallest, RunEnd::Finished),
        (smallest + 1, RunEnd::Finished),
    ] {
        for workflow in [chain_workflow(12), waiting_chain(12)] {
            let workflow = workflow.ok_or("the chain must compile")?;
            let name = workflow.node_count();
            let end = end_on_queue(capacity, workflow)?;
            if end != wanted {
                return Err(format!("queue of {capacity}, {name} nodes: {end:?}"));
            }
        }
    }
    Ok(())
}
