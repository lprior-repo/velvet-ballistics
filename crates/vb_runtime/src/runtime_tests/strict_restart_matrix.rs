// Child of repeated_timer_dst. Cold-restart matrix for the WaitUntil workflow
// that goes beyond strict_timer_recovery (which replays TLC edges with at most
// two restarts). Boundaries, by durable rows:
//   AfterFirst    - WaitScheduled(1) durable (9 rows), timer 1 pending;
//   Refusal       - WaitResolved(1) durable, WaitScheduled(2) refused (10 rows);
//   AfterSecond   - WaitScheduled(2) durable (12 rows), timer 2 pending;
//   FinishRefusal - WaitResolved(2) durable, the finish batch refused (13 rows).
// Helpers are local so that the sibling modules stay untouched.
use super::*;
use crate::RuntimeResult;
use crate::journal::SharedRuntimeJournal;
use crate::recovery::RuntimeRecoveryProduct;
use proptest::{prop_assert, prop_assert_eq};
use std::path::Path;
use vb_storage::EventSeq;
use vb_storage::recovery::complete_scalar::replay_complete_scalar;
use vb_storage::recovery::{
    RecoveryTerminalState, recover_runtime_frame_seed_from_events_with_workflow,
};

// Rejects exactly one follow-up batch. The triggering resolution is durable.
#[derive(Clone, Copy)]
enum Fault {
    Schedule,
    Finish,
}

struct RefuseBatch(StorageRuntimeJournal, Fault);

impl RuntimeJournal for RefuseBatch {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        self.0.durability_profile()
    }

    fn storage_journal(&self) -> Option<Arc<FjallJournal>> {
        self.0.storage_journal()
    }

    fn append(&self, event: RuntimeJournalEvent) -> RuntimeResult<()> {
        self.0.append(event)
    }

    fn append_admission_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: EventSeq,
        inputs: vb_storage::RunInputsRecord,
    ) -> RuntimeResult<()> {
        self.0.append_admission_batch(events, seq, inputs)
    }

    fn append_sequenced(&self, event: RuntimeJournalEvent, seq: EventSeq) -> RuntimeResult<()> {
        self.append_sequenced_batch(&[event], seq)
    }

    fn convert_to_storage_event(
        &self,
        event: RuntimeJournalEvent,
        seq: EventSeq,
    ) -> RuntimeResult<JournalEvent> {
        self.0.convert_to_storage_event(event, seq)
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: EventSeq,
    ) -> RuntimeResult<()> {
        for event in events {
            let operation = match (self.1, event) {
                (Fault::Schedule, RuntimeJournalEvent::WaitScheduled { run, step })
                    if *run == TRACE_RUN && step.get() == 2 =>
                {
                    "refused_second_schedule"
                }
                (Fault::Finish, RuntimeJournalEvent::RunFinished { run, .. })
                    if *run == TRACE_RUN =>
                {
                    "refused_finish"
                }
                _ => continue,
            };
            return Err(RuntimeError::UnsupportedOperation { operation });
        }
        self.0.append_sequenced_batch(events, seq)
    }

    fn probe(&self) -> RuntimeResult<()> {
        self.0.probe()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    AfterFirst,
    Refusal,
    AfterSecond,
    FinishRefusal,
}

type Rows = Vec<JournalEvent>;

// Everything observable after a restart and one tick, at one boundary.
#[derive(Debug, PartialEq)]
struct Snapshot {
    pc: StepIdx,
    executed: u64,
    slot: SlotValue,
    taint: Taint,
    pending: TimerEntry,
    rows: Rows,
}

struct Uninterrupted {
    first: TimerEntry,
    after_first: Snapshot,
    after_second: Snapshot,
    full: Rows,
}

// State left on disk when the first life crashes at `stop`.
struct Life {
    rows: Rows,
    first: TimerEntry,
    pending: Option<TimerEntry>,
}

fn refused(operation: &'static str) -> RuntimeError {
    RuntimeError::UnsupportedOperation { operation }
}

fn strict_runtime(port: SharedRuntimeJournal) -> TraceResult<Runtime> {
    Ok(Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig {
            policy: RuntimePolicy::Strict,
            ..runtime_config()
        },
        port,
    )?)
}

fn port(db: &Arc<FjallJournal>, fault: Option<Fault>) -> SharedRuntimeJournal {
    match fault {
        Some(fault) => Arc::new(RefuseBatch(StorageRuntimeJournal::strict(db.clone()), fault)),
        None => StorageRuntimeJournal::shared_strict(db.clone()),
    }
}

fn submit(db: &Arc<FjallJournal>, runtime: &mut Runtime) -> TraceResult<()> {
    let workflow = strict_workflow()?;
    vb_storage::submit_artifact_with_contracts(db, &workflow, RuntimePolicy::Strict, &[])?;
    runtime.submit_direct_with_grants_and_contracts(
        TRACE_RUN,
        workflow,
        CapabilitySet::empty(),
        Box::default(),
    )?;
    Ok(())
}

fn snapshot(runtime: &Runtime, db: &FjallJournal) -> TraceResult<Snapshot> {
    let state = runtime.inspect_run_state(TRACE_RUN)?;
    Ok(Snapshot {
        pc: state.frame.pc(),
        executed: state.frame.executed(),
        slot: state.frame.read_slot(SlotIdx::ZERO)?.clone(),
        taint: state.frame.read_taint(SlotIdx::ZERO)?,
        pending: runtime.capture_timer_entry(TRACE_RUN)?,
        rows: db.events_for_run_full(TRACE_RUN)?,
    })
}

// Slot 0 and its taint in the frame that replay recovers from durable rows.
fn replayed_slot0(
    rows: &[JournalEvent],
    workflow: &CompiledWorkflow,
) -> TraceResult<(SlotValue, Taint)> {
    let frame = replay_complete_scalar(rows, workflow)?
        .ok_or_else(|| TestCaseError::fail("scalar replay ineligible"))?
        .into_frame();
    Ok((frame.read_slot(SlotIdx::ZERO)?.clone(), frame.read_taint(SlotIdx::ZERO)?))
}

// The first life runs until `stop` and then returns, which drops every
// runtime and database handle. That return is the crash.
fn first_life(path: &Path, stop: Stop) -> TraceResult<Life> {
    let fault = match stop {
        Stop::AfterFirst | Stop::AfterSecond => None,
        Stop::Refusal => Some(Fault::Schedule),
        Stop::FinishRefusal => Some(Fault::Finish),
    };
    let db = Arc::new(FjallJournal::open(path, None)?);
    let mut runtime = strict_runtime(port(&db, fault))?;
    submit(&db, &mut runtime)?;
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    let first = runtime.capture_timer_entry(TRACE_RUN)?;
    if stop == Stop::AfterFirst {
        return Ok(Life {
            rows: db.events_for_run_full(TRACE_RUN)?,
            first,
            pending: Some(first),
        });
    }
    runtime.timer_entry_fired(first)?;
    if stop == Stop::Refusal {
        prop_assert_eq!(runtime.tick_all(), Err(refused("refused_second_schedule")));
        return Ok(Life {
            rows: db.events_for_run_full(TRACE_RUN)?,
            first,
            pending: None,
        });
    }
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    let second = runtime.capture_timer_entry(TRACE_RUN)?;
    if stop == Stop::AfterSecond {
        return Ok(Life {
            rows: db.events_for_run_full(TRACE_RUN)?,
            first,
            pending: Some(second),
        });
    }
    runtime.timer_entry_fired(second)?;
    prop_assert_eq!(runtime.tick_all(), Err(refused("refused_finish")));
    Ok(Life {
        rows: db.events_for_run_full(TRACE_RUN)?,
        first,
        pending: None,
    })
}

// Opens the journal, checks that opening appended nothing, recovers and
// resumes. No tick yet, so any row written here must come from recovery.
fn reopen(
    path: &Path,
    rows: &[JournalEvent],
    fault: Option<Fault>,
) -> TraceResult<(Runtime, Arc<FjallJournal>)> {
    let db = Arc::new(FjallJournal::open(path, None)?);
    prop_assert_eq!(db.events_for_run_full(TRACE_RUN)?, rows.to_vec());
    let runtime = strict_runtime(port(&db, fault))?;
    let product = runtime.recover_product(TRACE_RUN)?;
    prop_assert!(product.is_resumable(), "cold recovery returned {:?}", product);
    runtime.recover_and_resume(TRACE_RUN)?;
    prop_assert_eq!(
        db.events_for_run_full(TRACE_RUN)?,
        rows.to_vec(),
        "recovery appended rows before the first tick"
    );
    Ok((runtime, db))
}

fn reopen_ticked(path: &Path, rows: &[JournalEvent]) -> TraceResult<(Runtime, Arc<FjallJournal>)> {
    let (mut runtime, db) = reopen(path, rows, None)?;
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    Ok((runtime, db))
}

// A restart after the run has finished: recovery refuses and appends nothing.
fn terminal_reopen(path: &Path, full: &[JournalEvent]) -> TestCaseResult {
    let db = Arc::new(FjallJournal::open(path, None)?);
    prop_assert_eq!(db.events_for_run_full(TRACE_RUN)?, full.to_vec());
    let runtime = strict_runtime(StorageRuntimeJournal::shared_strict(db.clone()))?;
    prop_assert_eq!(
        runtime.recover_and_resume(TRACE_RUN),
        Err(RuntimeError::RecoveryCannotResume {
            reason: "terminal_state".into()
        })
    );
    prop_assert_eq!(db.events_for_run_full(TRACE_RUN)?, full.to_vec());
    Ok(())
}

fn uninterrupted(path: &Path) -> TraceResult<Uninterrupted> {
    let db = Arc::new(FjallJournal::open(path, None)?);
    let mut runtime = strict_runtime(StorageRuntimeJournal::shared_strict(db.clone()))?;
    submit(&db, &mut runtime)?;
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    let first = runtime.capture_timer_entry(TRACE_RUN)?;
    let after_first = snapshot(&runtime, &db)?;
    runtime.timer_entry_fired(first)?;
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    let after_second = snapshot(&runtime, &db)?;
    runtime.timer_entry_fired(after_second.pending)?;
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    prop_assert_eq!(runtime.counters_snapshot().runs_completed, 1);
    Ok(Uninterrupted {
        first,
        after_first,
        after_second,
        full: db.events_for_run_full(TRACE_RUN)?,
    })
}

// Fires pending waits until the run completes, then returns the full history.
fn finish(runtime: &mut Runtime, db: &FjallJournal) -> TraceResult<Rows> {
    for _ in 0..2 {
        if runtime.counters_snapshot().runs_completed == 1 {
            break;
        }
        let pending = runtime.capture_timer_entry(TRACE_RUN)?;
        runtime.timer_entry_fired(pending)?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
    }
    prop_assert_eq!(runtime.counters_snapshot().runs_completed, 1);
    Ok(db.events_for_run_full(TRACE_RUN)?)
}

// Step numbers of wait rows: resolutions when `resolved`, else schedules.
fn wait_steps(rows: &[JournalEvent], resolved: bool) -> Vec<StepIdx> {
    rows.iter()
        .filter_map(|row| match row {
            JournalEvent::WaitScheduledEvent { step, .. } if !resolved => Some(*step),
            JournalEvent::WaitResolvedEvent { step, .. } if resolved => Some(*step),
            _ => None,
        })
        .collect()
}

fn finished_count(rows: &[JournalEvent]) -> usize {
    rows.iter()
        .filter(|row| matches!(row, JournalEvent::RunFinished { .. }))
        .count()
}

fn repeated_crashes_at_every_boundary(reference: &Uninterrupted) -> TestCaseResult {
    for stop in [Stop::AfterFirst, Stop::Refusal, Stop::AfterSecond] {
        let dir = tempfile::tempdir()?;
        let life = first_life(dir.path(), stop)?;
        let expected = if stop == Stop::AfterFirst {
            &reference.after_first
        } else {
            &reference.after_second
        };
        let mut rows = life.rows;
        // Three restarts in a row with no progress between them. Each one
        // recovers, ticks once and must land on the uninterrupted state at
        // the same logical boundary. After a refused schedule, the first
        // tick appends wait 2 exactly once; later rounds see that state.
        for round in 0..3 {
            let (mut runtime, db) = reopen(dir.path(), &rows, None)?;
            prop_assert_eq!(runtime.tick_all(), Ok(true), "{:?} round {}", stop, round);
            prop_assert_eq!(&snapshot(&runtime, &db)?, expected, "{:?} round {}", stop, round);
            rows = db.events_for_run_full(TRACE_RUN)?;
        }
        let (mut runtime, db) = reopen(dir.path(), &rows, None)?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        prop_assert_eq!(finish(&mut runtime, &db)?, reference.full.clone(), "{:?}", stop);
    }
    Ok(())
}

// Refused finish: wait 2 is resolved and durable. Round 0 finishes the run.
// Rounds 1 and 2 hit a terminal run and must append nothing.
fn repeated_finish_refusal(path: &Path, reference: &Uninterrupted) -> TestCaseResult {
    let life = first_life(path, Stop::FinishRefusal)?;
    prop_assert_eq!(
        Some(life.rows.as_slice()),
        reference.full.get(..13),
        "FinishRefusal must hold exactly the first 13 rows"
    );
    let (mut runtime, db) = reopen(path, &life.rows, None)?;
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    prop_assert_eq!(db.events_for_run_full(TRACE_RUN)?, reference.full.clone());
    prop_assert_eq!(runtime.counters_snapshot().runs_completed, 1);
    drop(runtime);
    drop(db);
    terminal_reopen(path, &reference.full)?;
    terminal_reopen(path, &reference.full)
}

#[test]
fn strict_restart_matrix_repeated_crashes_at_every_boundary() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || -> TestCaseResult {
        let dir = tempfile::tempdir()?;
        let reference = uninterrupted(dir.path())?;
        prop_assert_eq!(
            (reference.first.run, reference.first.kind, reference.first.deadline),
            (TRACE_RUN, PendingTimerKind::Wait, at)
        );
        repeated_crashes_at_every_boundary(&reference)?;
        let finish_dir = tempfile::tempdir()?;
        repeated_finish_refusal(finish_dir.path(), &reference)
    })
}

#[test]
fn strict_restart_matrix_crash_chain_across_boundaries() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || -> TestCaseResult {
        let reference_dir = tempfile::tempdir()?;
        let reference = uninterrupted(reference_dir.path())?;
        let dir = tempfile::tempdir()?;
        let life = first_life(dir.path(), Stop::AfterFirst)?;

        // Boundary 1 to boundary 2: progress under a refused schedule.
        let (mut runtime, db) = reopen(dir.path(), &life.rows, Some(Fault::Schedule))?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        prop_assert_eq!(snapshot(&runtime, &db)?, reference.after_first);
        runtime.timer_entry_fired(life.first)?;
        prop_assert_eq!(runtime.tick_all(), Err(refused("refused_second_schedule")));
        let state = runtime.inspect_run_state(TRACE_RUN)?;
        prop_assert_eq!((state.frame.pc(), state.frame.executed()), (StepIdx::new(2), 2));
        let boundary_two = db.events_for_run_full(TRACE_RUN)?;
        prop_assert!(
            matches!(boundary_two.strip_prefix(life.rows.as_slice()),
                Some([JournalEvent::WaitResolvedEvent { run, step, attempt: 1, .. }])
                    if *run == TRACE_RUN && step.get() == 1),
            "expected only the first resolution after boundary 1, got {:?}",
            boundary_two
        );
        drop(runtime);
        drop(db);

        // Boundary 2 to boundary 3: the normal port schedules wait 2 (2 to 3).
        let (mut runtime, db) = reopen(dir.path(), &boundary_two, None)?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        let boundary_three = snapshot(&runtime, &db)?;
        prop_assert_eq!(boundary_three.executed, 3);
        prop_assert_eq!(&boundary_three, &reference.after_second);
        drop(runtime);
        drop(db);

        // Boundary 3 to boundary 4: progress under a refused finish.
        let (mut runtime, db) = reopen(dir.path(), &boundary_three.rows, Some(Fault::Finish))?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        let token = snapshot(&runtime, &db)?.pending;
        runtime.timer_entry_fired(token)?;
        prop_assert_eq!(runtime.tick_all(), Err(refused("refused_finish")));
        let state = runtime.inspect_run_state(TRACE_RUN)?;
        prop_assert_eq!((state.frame.pc(), state.frame.executed()), (StepIdx::new(3), 3));
        let boundary_four = db.events_for_run_full(TRACE_RUN)?;
        prop_assert_eq!(Some(boundary_four.as_slice()), reference.full.get(..13));
        drop(runtime);
        drop(db);

        // Boundary 4 to complete. The Finish batch is charged once.
        let (mut runtime, db) = reopen(dir.path(), &boundary_four, None)?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        let full = finish(&mut runtime, &db)?;
        prop_assert_eq!(&full, &reference.full);
        prop_assert_eq!(wait_steps(&full, true), vec![StepIdx::new(1), StepIdx::new(2)]);
        prop_assert_eq!(wait_steps(&full, false), vec![StepIdx::new(1), StepIdx::new(2)]);
        prop_assert_eq!(finished_count(&full), 1);
        let workflow = strict_workflow()?;
        let final_frame = replay_complete_scalar(&full, &workflow)?
            .ok_or_else(|| TestCaseError::fail("complete history skipped scalar replay"))?
            .into_frame();
        prop_assert_eq!(final_frame.executed(), 4);
        Ok(())
    })
}

#[test]
fn strict_restart_matrix_reopen_after_terminal_completion() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || -> TestCaseResult {
        let dir = tempfile::tempdir()?;
        let life = first_life(dir.path(), Stop::AfterSecond)?;
        let second = life
            .pending
            .ok_or_else(|| TestCaseError::fail("missing second wait"))?;
        let (mut runtime, db) = reopen_ticked(dir.path(), &life.rows)?;
        runtime.timer_entry_fired(second)?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        let full = db.events_for_run_full(TRACE_RUN)?;
        drop(runtime);
        drop(db);

        let db = Arc::new(FjallJournal::open(dir.path(), None)?);
        prop_assert_eq!(db.events_for_run_full(TRACE_RUN)?, full.clone());
        let runtime = strict_runtime(StorageRuntimeJournal::shared_strict(db.clone()))?;
        let product = runtime.recover_product(TRACE_RUN)?;
        prop_assert!(
            matches!(product, RuntimeRecoveryProduct::CannotResume(_)),
            "finished run recovered as {:?}",
            product
        );
        prop_assert_eq!(product.cannot_resume_reason(), Some("terminal_state"));
        prop_assert_eq!(
            product.summary().terminal,
            Some(RecoveryTerminalState::Finished {
                result: SlotIdx::ZERO
            })
        );
        prop_assert_eq!(
            runtime.recover_and_resume(TRACE_RUN),
            Err(RuntimeError::RecoveryCannotResume {
                reason: "terminal_state".into()
            })
        );
        // The fresh runtime never registered the finished run, so a token
        // for it is unknown (RunNotFound), not a pending-timer mismatch.
        prop_assert_eq!(runtime.timer_entry_fired(life.first), Err(RuntimeError::RunNotFound));
        prop_assert_eq!(runtime.timer_entry_fired(second), Err(RuntimeError::RunNotFound));
        prop_assert_eq!(db.events_for_run_full(TRACE_RUN)?, full);
        Ok(())
    })
}

#[test]
fn strict_restart_matrix_queued_duplicate_after_reopen() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || -> TestCaseResult {
        let reference_dir = tempfile::tempdir()?;
        let reference = uninterrupted(reference_dir.path())?;
        for stop in [Stop::AfterFirst, Stop::Refusal, Stop::AfterSecond] {
            let pending_token = if stop == Stop::AfterFirst {
                reference.first
            } else {
                reference.after_second.pending
            };
            let dir = tempfile::tempdir()?;
            let life = first_life(dir.path(), stop)?;
            let (mut runtime, db) = reopen_ticked(dir.path(), &life.rows)?;
            // Both deliveries pass the identity check. Dispatch must reject
            // the second one, and it must not resolve anything.
            runtime.timer_entry_fired(pending_token)?;
            runtime.timer_entry_fired(pending_token)?;
            prop_assert_eq!(runtime.tick_all(), Ok(true), "{:?} queued fire", stop);
            prop_assert_eq!(
                runtime.tick_all(),
                Err(RuntimeError::InvalidTimerFire),
                "{:?} queued duplicate",
                stop
            );
            let rows = db.events_for_run_full(TRACE_RUN)?;
            prop_assert_eq!(finished_count(&rows), usize::from(stop != Stop::AfterFirst));
            let full = finish(&mut runtime, &db)?;
            prop_assert_eq!(&full, &reference.full, "{:?}", stop);
            prop_assert_eq!(wait_steps(&full, true), vec![StepIdx::new(1), StepIdx::new(2)]);
            prop_assert_eq!(wait_steps(&full, false), vec![StepIdx::new(1), StepIdx::new(2)]);
        }
        Ok(())
    })
}

#[test]
fn strict_restart_matrix_recovered_slots_and_taints_match_uninterrupted() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || -> TestCaseResult {
        let reference_dir = tempfile::tempdir()?;
        let reference = uninterrupted(reference_dir.path())?;
        let workflow = strict_workflow()?;
        prop_assert_eq!(reference.after_first.slot.clone(), SlotValue::I64(0));
        prop_assert_eq!(reference.after_first.taint, Taint::Clean);
        // Live frames: the recovered frame after one tick, against the
        // uninterrupted frame at the same boundary.
        for (stop, expected) in [
            (Stop::AfterFirst, &reference.after_first),
            (Stop::Refusal, &reference.after_second),
            (Stop::AfterSecond, &reference.after_second),
        ] {
            let dir = tempfile::tempdir()?;
            let life = first_life(dir.path(), stop)?;
            let (mut runtime, db) = reopen_ticked(dir.path(), &life.rows)?;
            let recovered = snapshot(&runtime, &db)?;
            prop_assert_eq!(
                (&recovered.slot, recovered.taint),
                (&expected.slot, expected.taint),
                "{:?} slot 0 value and taint",
                stop
            );
            prop_assert_eq!(&recovered, expected, "{:?} boundary state", stop);
            let full = finish(&mut runtime, &db)?;
            prop_assert_eq!(full, reference.full.clone(), "{:?} final history", stop);
        }
        // Every boundary, including the refused finish where no live frame
        // remains after the tick: the frame recovered from the durable rows.
        for len in [9, 10, 12, 13] {
            let durable = reference
                .full
                .get(..len)
                .ok_or_else(|| TestCaseError::fail("boundary length out of range"))?;
            let at_boundary = replayed_slot0(durable, &workflow)?;
            prop_assert_eq!(at_boundary.0, SlotValue::I64(0), "slot 0 at {} rows", len);
            prop_assert_eq!(at_boundary.1, Taint::Clean, "taint at {} rows", len);
        }
        Ok(())
    })
}

// Hand-written from the durable event kinds of a completed run, in order:
//  0 RunAccepted            8 WaitScheduled(1)     13 StepStarted(3)
//  1 RunAdmissionBudget     9 WaitResolved(1)      14 StepSucceeded(3)
//  2 CompatibilityDecision 10 StepStarted(2)       15 RunFinished
//  3 RunBudgetOrigin       11 WaitScheduled(2)
//  4 StepStarted(0)        12 WaitResolved(2)
//  5 SlotWritten(0)
//  6 StepSucceeded(0)
//  7 StepStarted(1)
// Entry n is the state a prefix of length n may reach as (pc, executed):
// the executed count is the number of StepStarted rows, and pc is the next
// step after the last durable success or resolution. None means the prefix
// holds a started wait with no schedule, so recovery must fail.
const PREFIX_STATES: [Option<(u16, u64)>; 16] = [
    Some((0, 0)),
    Some((0, 0)),
    Some((0, 0)),
    Some((0, 0)),
    Some((0, 0)),
    Some((0, 1)),
    Some((0, 1)),
    Some((1, 1)),
    None,
    Some((1, 2)),
    Some((2, 2)),
    None,
    Some((2, 3)),
    Some((3, 3)),
    Some((3, 4)),
    Some((3, 4)),
];

// Any error is acceptable. An Ok seed must match the table exactly, and a
// None entry must never produce an Ok seed.
fn check_recovery(
    events: &[JournalEvent],
    expected: Option<(u16, u64)>,
    workflow: &CompiledWorkflow,
) -> TestCaseResult {
    let Ok(product) = recover_runtime_frame_seed_from_events_with_workflow(events, workflow) else {
        return Ok(());
    };
    let Some((pc, executed)) = expected else {
        return Err(TestCaseError::fail(format!(
            "{}-row history recovered at pc {:?} with a started wait and no schedule",
            events.len(),
            product.seed().pc
        )));
    };
    prop_assert_eq!(product.seed().pc, StepIdx::new(pc), "{}-row history", events.len());
    // Scalar replay is ineligible for a wait plan until its first wait is
    // scheduled, so the summary's StepStarted count is the other witness.
    prop_assert_eq!(product.summary().steps_started, executed);
    if let Some(replay) = replay_complete_scalar(events, workflow)? {
        prop_assert_eq!(replay.into_frame().executed(), executed);
    }
    Ok(())
}

#[test]
fn strict_restart_matrix_incomplete_histories_fail_closed_or_recover_exactly() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || -> TestCaseResult {
        let workflow = strict_workflow()?;
        let dir = tempfile::tempdir()?;
        let full = uninterrupted(dir.path())?.full;
        prop_assert_eq!(full.len(), PREFIX_STATES.len());
        for (len, expected) in PREFIX_STATES.iter().enumerate() {
            let prefix = full
                .get(..len)
                .ok_or_else(|| TestCaseError::fail("prefix length out of range"))?;
            check_recovery(prefix, *expected, &workflow)?;
        }
        // Removing one interior row must fail or leave the state that the
        // rows before the hole support, never a further-advanced pc.
        for (index, expected) in PREFIX_STATES.iter().enumerate() {
            let mut holed = full.clone();
            holed.remove(index);
            check_recovery(&holed, *expected, &workflow)?;
        }
        Ok(())
    })
}
