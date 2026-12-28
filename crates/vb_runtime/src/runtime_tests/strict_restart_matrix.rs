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

#[derive(Clone, Copy)]
pub(super) enum Fault {
    Schedule,
    Finish,
}

pub(super) fn port(db: &Arc<FjallJournal>, fault: Option<Fault>) -> SharedRuntimeJournal {
    let Some(fault) = fault else {
        return StorageRuntimeJournal::shared_strict(db.clone());
    };
    super::super::batch_port::intercept(db, move |inner, events, seq| {
        for event in events {
            let operation = match (fault, event) {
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
        inner.append_sequenced_batch(events, seq)
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    AfterFirst,
    Refusal,
    AfterSecond,
    FinishRefusal,
}

type Rows = Vec<JournalEvent>;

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

struct Life {
    rows: Rows,
    first: TimerEntry,
    pending: Option<TimerEntry>,
}

fn refused(operation: &'static str) -> RuntimeError {
    RuntimeError::UnsupportedOperation { operation }
}

pub(super) fn strict_runtime(port: SharedRuntimeJournal) -> TraceResult<Runtime> {
    Ok(Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig {
            policy: RuntimePolicy::Strict,
            ..runtime_config()
        },
        port,
    )?)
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

fn replayed_slot0(
    rows: &[JournalEvent],
    workflow: &CompiledWorkflow,
) -> TraceResult<(SlotValue, Taint)> {
    let frame = replay_complete_scalar(rows, workflow)?
        .ok_or_else(|| TestCaseError::fail("scalar replay ineligible"))?
        .into_frame();
    Ok((
        frame.read_slot(SlotIdx::ZERO)?.clone(),
        frame.read_taint(SlotIdx::ZERO)?,
    ))
}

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

fn reopen(
    path: &Path,
    rows: &[JournalEvent],
    fault: Option<Fault>,
) -> TraceResult<(Runtime, Arc<FjallJournal>)> {
    let db = Arc::new(FjallJournal::open(path, None)?);
    prop_assert_eq!(db.events_for_run_full(TRACE_RUN)?, rows.to_vec());
    let runtime = strict_runtime(port(&db, fault))?;
    let product = runtime.recover_product(TRACE_RUN)?;
    prop_assert!(
        product.is_resumable(),
        "cold recovery returned {:?}",
        product
    );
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
        for round in 0..3 {
            let (mut runtime, db) = reopen(dir.path(), &rows, None)?;
            prop_assert_eq!(runtime.tick_all(), Ok(true), "{:?} round {}", stop, round);
            prop_assert_eq!(
                &snapshot(&runtime, &db)?,
                expected,
                "{:?} round {}",
                stop,
                round
            );
            rows = db.events_for_run_full(TRACE_RUN)?;
        }
        let (mut runtime, db) = reopen(dir.path(), &rows, None)?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        prop_assert_eq!(
            finish(&mut runtime, &db)?,
            reference.full.clone(),
            "{:?}",
            stop
        );
    }
    Ok(())
}

fn repeated_finish_refusal(path: &Path, reference: &Uninterrupted) -> TestCaseResult {
    let life = first_life(path, Stop::FinishRefusal)?;
    prop_assert_eq!(
        Some(life.rows.as_slice()),
        reference.full.get(..15),
        "FinishRefusal must hold exactly the first 15 rows"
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
            (
                reference.first.run,
                reference.first.kind,
                reference.first.deadline
            ),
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

        let (mut runtime, db) = reopen(dir.path(), &life.rows, Some(Fault::Schedule))?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        prop_assert_eq!(snapshot(&runtime, &db)?, reference.after_first);
        runtime.timer_entry_fired(life.first)?;
        prop_assert_eq!(runtime.tick_all(), Err(refused("refused_second_schedule")));
        let state = runtime.inspect_run_state(TRACE_RUN)?;
        prop_assert_eq!(
            (state.frame.pc(), state.frame.executed()),
            (StepIdx::new(2), 2)
        );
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

        let (mut runtime, db) = reopen(dir.path(), &boundary_two, None)?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        let boundary_three = snapshot(&runtime, &db)?;
        prop_assert_eq!(boundary_three.executed, 3);
        prop_assert_eq!(&boundary_three, &reference.after_second);
        drop(runtime);
        drop(db);

        let (mut runtime, db) = reopen(dir.path(), &boundary_three.rows, Some(Fault::Finish))?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        let token = snapshot(&runtime, &db)?.pending;
        runtime.timer_entry_fired(token)?;
        prop_assert_eq!(runtime.tick_all(), Err(refused("refused_finish")));
        let state = runtime.inspect_run_state(TRACE_RUN)?;
        prop_assert_eq!(
            (state.frame.pc(), state.frame.executed()),
            (StepIdx::new(3), 3)
        );
        let boundary_four = db.events_for_run_full(TRACE_RUN)?;
        prop_assert_eq!(Some(boundary_four.as_slice()), reference.full.get(..15));
        drop(runtime);
        drop(db);

        let (mut runtime, db) = reopen(dir.path(), &boundary_four, None)?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        let full = finish(&mut runtime, &db)?;
        prop_assert_eq!(&full, &reference.full);
        prop_assert_eq!(
            wait_steps(&full, true),
            vec![StepIdx::new(1), StepIdx::new(2)]
        );
        prop_assert_eq!(
            wait_steps(&full, false),
            vec![StepIdx::new(1), StepIdx::new(2)]
        );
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
        prop_assert_eq!(
            runtime.timer_entry_fired(life.first),
            Err(RuntimeError::RunNotFound)
        );
        prop_assert_eq!(
            runtime.timer_entry_fired(second),
            Err(RuntimeError::RunNotFound)
        );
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
            prop_assert_eq!(
                wait_steps(&full, true),
                vec![StepIdx::new(1), StepIdx::new(2)]
            );
            prop_assert_eq!(
                wait_steps(&full, false),
                vec![StepIdx::new(1), StepIdx::new(2)]
            );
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
        for len in [10, 11, 14, 15] {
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

pub(super) struct CountingJournal {
    pub(super) inner: StorageRuntimeJournal,
    pub(super) db: Arc<FjallJournal>,
    pub(super) log: std::sync::Mutex<Vec<(&'static str, usize)>>,
}

impl CountingJournal {
    fn record(&self, op: &'static str) -> RuntimeResult<()> {
        let length = self
            .db
            .events_for_run_full(TRACE_RUN)
            .map_err(RuntimeError::from)?
            .len();
        if let Ok(mut log) = self.log.lock() {
            log.push((op, length));
        }
        Ok(())
    }
}

impl RuntimeJournal for CountingJournal {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        self.inner.durability_profile()
    }

    fn storage_journal(&self) -> Option<Arc<FjallJournal>> {
        self.inner.storage_journal()
    }

    fn append(&self, event: RuntimeJournalEvent) -> RuntimeResult<()> {
        self.inner.append(event)?;
        self.record("append")
    }

    fn append_admission_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: EventSeq,
        inputs: vb_storage::RunInputsRecord,
    ) -> RuntimeResult<()> {
        self.inner.append_admission_batch(events, seq, inputs)?;
        self.record("admission")
    }

    fn append_sequenced(&self, event: RuntimeJournalEvent, seq: EventSeq) -> RuntimeResult<()> {
        self.append_sequenced_batch(&[event], seq)
    }

    fn convert_to_storage_event(
        &self,
        event: RuntimeJournalEvent,
        seq: EventSeq,
    ) -> RuntimeResult<JournalEvent> {
        self.inner.convert_to_storage_event(event, seq)
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: EventSeq,
    ) -> RuntimeResult<()> {
        self.inner.append_sequenced_batch(events, seq)?;
        self.record("batch")
    }

    fn probe(&self) -> RuntimeResult<()> {
        self.inner.probe()
    }
}

pub(super) fn label(row: &JournalEvent) -> String {
    match row {
        JournalEvent::RunAccepted { .. } => "Accepted".into(),
        JournalEvent::RunAdmissionBudget { .. } => "AdmissionBudget".into(),
        JournalEvent::CompatibilityDecisionEvent { .. } => "Compat".into(),
        JournalEvent::RunBudgetOriginEvent { .. } => "BudgetOrigin".into(),
        JournalEvent::StepStarted { step, .. } => format!("Start{}", step.get()),
        JournalEvent::SlotWrittenEvent { slot, .. } => format!("Slot{slot:?}"),
        JournalEvent::StepSucceeded { step, .. } => format!("Ok{}", step.get()),
        JournalEvent::SuspensionDeadlineEvent { step, .. } => format!("Due{}", step.get()),
        JournalEvent::WaitScheduledEvent { step, .. } => format!("Sch{}", step.get()),
        JournalEvent::WaitResolvedEvent { step, .. } => format!("Res{}", step.get()),
        JournalEvent::RunFinished { .. } => "Finished".into(),
        JournalEvent::RunFailedEvent { .. } => "Failed".into(),
        JournalEvent::RetryCheckpoint { .. } => "RetryCkpt".into(),
        JournalEvent::RunCancelled { .. } => "Cancelled".into(),
        JournalEvent::RunResumed { .. } => "Resumed".into(),
        JournalEvent::RunKilled { .. } => "Killed".into(),
        other => format!("{other:?}").chars().take(24).collect(),
    }
}

fn labels(rows: &[JournalEvent]) -> String {
    rows.iter().map(label).collect::<Vec<_>>().join(",")
}

/// Rows as a damaged store may hold them. The journal itself refuses a hole.
fn seed_rows(db: &FjallJournal, rows: &[JournalEvent]) -> TraceResult<()> {
    for row in rows {
        db.insert_event_unchecked(row)?;
    }
    db.persist_strict()?;
    Ok(())
}

fn seed_journal(
    path: &Path,
    workflow: &CompiledWorkflow,
    inputs: &vb_storage::RunInputsRecord,
    admission: &[JournalEvent],
    rows: &[JournalEvent],
) -> TraceResult<Arc<FjallJournal>> {
    let db = Arc::new(FjallJournal::open(path, None)?);
    vb_storage::submit_artifact_with_contracts(&db, workflow, RuntimePolicy::Strict, &[])?;
    if rows.get(..admission.len()) == Some(admission) {
        db.append_runtime_admission_batch(
            admission,
            inputs,
            vb_storage::DurabilityProfile::Strict,
        )?;
        if let Some(rest) = rows.get(admission.len()..) {
            seed_rows(&db, rest)?;
        }
    } else {
        seed_rows(&db, rows)?;
    }
    Ok(db)
}

pub(super) struct Observation {
    pub(super) product: String,
    pub(super) resume: String,
    pub(super) tick: String,
    pub(super) state: Option<(StepIdx, u64)>,
    pub(super) combined: Rows,
}

fn observe(
    path: &Path,
    workflow: &CompiledWorkflow,
    inputs: &vb_storage::RunInputsRecord,
    admission: &[JournalEvent],
    rows: &[JournalEvent],
) -> TraceResult<Observation> {
    let db = seed_journal(path, workflow, inputs, admission, rows)?;
    let mut runtime = strict_runtime(StorageRuntimeJournal::shared_strict(db.clone()))?;
    let product = match runtime.recover_product(TRACE_RUN) {
        Ok(product) => match product.cannot_resume_reason() {
            Some(reason) => format!("CannotResume({reason})"),
            None if product.is_resumable() => "Resumable".into(),
            None => "SummaryOnly".into(),
        },
        Err(error) => format!("Err({error:?})"),
    };
    let resume = format!("{:?}", runtime.recover_and_resume(TRACE_RUN));
    let tick = format!("{:?}", runtime.tick_all());
    let state = runtime
        .inspect_run_state(TRACE_RUN)
        .ok()
        .map(|state| (state.frame.pc(), state.frame.executed()));
    let combined = db.events_for_run_full(TRACE_RUN)?;
    Ok(Observation {
        product,
        resume,
        tick,
        state,
        combined,
    })
}

fn reference_history(path: &Path) -> TraceResult<(Rows, vb_storage::RunInputsRecord)> {
    let full = uninterrupted(path)?.full;
    let db = FjallJournal::open(path, None)?;
    let inputs = db
        .run_inputs(TRACE_RUN)?
        .ok_or_else(|| TestCaseError::fail("missing run inputs"))?;
    Ok((full, inputs))
}

#[test]
fn strict_restart_matrix_commit_boundaries_are_atomic_batches() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || -> TestCaseResult {
        let dir = tempfile::tempdir()?;
        let db = Arc::new(FjallJournal::open(dir.path(), None)?);
        let journal = Arc::new(CountingJournal {
            inner: StorageRuntimeJournal::strict(db.clone()),
            db: db.clone(),
            log: std::sync::Mutex::new(Vec::new()),
        });
        let mut runtime = strict_runtime(journal.clone())?;
        submit(&db, &mut runtime)?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        let first = runtime.capture_timer_entry(TRACE_RUN)?;
        runtime.timer_entry_fired(first)?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        let second = runtime.capture_timer_entry(TRACE_RUN)?;
        runtime.timer_entry_fired(second)?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        let log = journal
            .log
            .lock()
            .map_err(|_| TestCaseError::fail("journal log poisoned"))?
            .clone();
        let lengths: Vec<usize> = log.iter().map(|(_, length)| *length).collect();
        prop_assert_eq!(lengths, vec![4, 10, 11, 14, 15, 18]);
        Ok(())
    })
}

#[test]
fn strict_restart_matrix_legal_boundaries_recover_exactly() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || -> TestCaseResult {
        let workflow = strict_workflow()?;
        let reference_dir = tempfile::tempdir()?;
        let (full, inputs) = reference_history(reference_dir.path())?;
        let admission = full
            .get(..4)
            .ok_or_else(|| TestCaseError::fail("short history"))?
            .to_vec();
        for (length, (pc, executed)) in [(10, (1, 2)), (11, (2, 2)), (14, (2, 3)), (15, (3, 3))] {
            let rows = full
                .get(..length)
                .ok_or_else(|| TestCaseError::fail("boundary length out of range"))?;
            let seed = recover_runtime_frame_seed_from_events_with_workflow(rows, &workflow)?;
            prop_assert_eq!(seed.seed().pc, StepIdx::new(pc), "length {}", length);
            let frame = replay_complete_scalar(rows, &workflow)?
                .ok_or_else(|| TestCaseError::fail("boundary skipped scalar replay"))?
                .into_frame();
            prop_assert_eq!(
                (frame.pc(), frame.executed()),
                (StepIdx::new(pc), executed),
                "length {}",
                length
            );
        }
        for (length, expected) in [
            (4, Some((1, 2))),
            (10, Some((1, 2))),
            (11, Some((2, 3))),
            (14, Some((2, 3))),
        ] {
            let rows = full
                .get(..length)
                .ok_or_else(|| TestCaseError::fail("boundary length out of range"))?;
            let dir = tempfile::tempdir()?;
            let obs = observe(dir.path(), &workflow, &inputs, &admission, rows)?;
            prop_assert_eq!(obs.product.as_str(), "Resumable", "length {}", length);
            prop_assert_eq!(obs.resume.as_str(), "Ok(())", "length {}", length);
            prop_assert_eq!(obs.tick.as_str(), "Ok(true)", "length {}", length);
            prop_assert_eq!(
                obs.state.map(|(pc, executed)| (pc.get(), executed)),
                expected,
                "length {}",
                length
            );
        }
        let rows = full
            .get(..15)
            .ok_or_else(|| TestCaseError::fail("length 15"))?;
        let dir = tempfile::tempdir()?;
        let obs = observe(dir.path(), &workflow, &inputs, &admission, rows)?;
        prop_assert_eq!(obs.product.as_str(), "Resumable");
        prop_assert_eq!(
            labels(obs.combined.get(15..).unwrap_or_default()),
            "Start3,Ok3,Finished"
        );
        let dir = tempfile::tempdir()?;
        let obs = observe(dir.path(), &workflow, &inputs, &admission, &full)?;
        prop_assert_eq!(obs.product.as_str(), "CannotResume(terminal_state)");
        prop_assert_eq!(obs.combined.len(), 18);
        Ok(())
    })
}

pub(super) fn violations(
    rows: &[JournalEvent],
    obs: &Observation,
    workflow: &CompiledWorkflow,
) -> TraceResult<Vec<String>> {
    let mut found = Vec::new();
    if !obs.combined.starts_with(rows) {
        found.push("pre-existing durable rows were rewritten".to_string());
    }
    let appended = obs.combined.get(rows.len()..).unwrap_or_default();
    let succeeded: Vec<StepIdx> = rows
        .iter()
        .filter_map(|row| match row {
            JournalEvent::StepSucceeded { step, .. } => Some(*step),
            _ => None,
        })
        .collect();
    for (index, row) in appended.iter().enumerate() {
        match row {
            JournalEvent::StepStarted { step, .. } | JournalEvent::StepSucceeded { step, .. }
                if succeeded.contains(step) =>
            {
                found.push(format!(
                    "re-executed durably succeeded step: {}",
                    label(row)
                ));
            }
            JournalEvent::SlotWrittenEvent { slot, .. }
                if rows.iter().any(|prior| matches!(prior, JournalEvent::SlotWrittenEvent { slot: written, .. } if written == slot)) =>
            {
                let new_writer = index.checked_sub(1).and_then(|start| appended.get(start..));
                if !matches!(
                    new_writer,
                    Some([JournalEvent::StepStarted { step, .. }, _,
                          JournalEvent::StepSucceeded { step: done, output, .. }, ..])
                        if step == done && output == slot && !succeeded.contains(step)
                            && workflow.node(*step).is_some_and(|node| node.output.slot() == Some(*slot))
                            && rows.iter().any(|prior| matches!(prior,
                                JournalEvent::StepSucceeded { output: old, .. } if old == slot))
                ) {
                    found.push(format!("second write of a durable slot: {}", label(row)));
                }
            }
            _ => {}
        }
    }
    let mut starts = std::collections::BTreeMap::new();
    let mut waits = std::collections::BTreeMap::new();
    for row in &obs.combined {
        match row {
            JournalEvent::StepStarted { step, .. } => {
                *starts.entry(step.get()).or_insert(0_u32) += 1;
            }
            JournalEvent::WaitScheduledEvent { step, .. } => {
                *waits.entry((step.get(), true)).or_insert(0_u32) += 1;
            }
            JournalEvent::WaitResolvedEvent { step, .. } => {
                *waits.entry((step.get(), false)).or_insert(0_u32) += 1;
            }
            _ => {}
        }
    }
    for (step, count) in starts {
        if count > 1 {
            found.push(format!("step {step} started {count} times (charged twice)"));
        }
    }
    for ((step, scheduled), count) in waits {
        if count > 1 {
            let kind = if scheduled { "scheduled" } else { "resolved" };
            found.push(format!("wait {step} {kind} {count} times"));
        }
    }
    let bound = rows
        .iter()
        .filter_map(|row| match row {
            JournalEvent::StepSucceeded { step, .. }
            | JournalEvent::WaitResolvedEvent { step, .. } => Some(step.get().saturating_add(1)),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    if let Ok(seed) = recover_runtime_frame_seed_from_events_with_workflow(rows, workflow)
        && seed.seed().pc.get() > bound
    {
        found.push(format!(
            "storage pc {:?} is ahead of evidence bound {bound}",
            seed.seed().pc
        ));
    }
    Ok(found)
}

fn check_sequence_hole(
    db: Arc<FjallJournal>,
    rows: &[JournalEvent],
    hole: usize,
) -> TestCaseResult {
    let next = rows
        .get(hole)
        .ok_or_else(|| TestCaseError::fail("hole lacks successor"))?;
    let expected = EventSeq::new(u64::try_from(hole)?);
    let gap = vb_storage::JournalError::SequenceGap {
        expected,
        actual: next.seq(),
    };
    let refusal = || RuntimeError::Recovery {
        error: gap.to_string(),
    };
    let mut runtime = strict_runtime(StorageRuntimeJournal::shared_strict(db.clone()))?;
    prop_assert_eq!(runtime.recover_product(TRACE_RUN).err(), Some(refusal()));
    prop_assert_eq!(runtime.recover_and_resume(TRACE_RUN), Err(refusal()));
    runtime.tick_all()?;
    prop_assert!(matches!(
        runtime.inspect_run_state(TRACE_RUN),
        Err(RuntimeError::RunNotFound)
    ));
    prop_assert!(
        matches!(db.events_for_run_full(TRACE_RUN),
        Err(vb_storage::JournalError::SequenceGap { expected: missing, actual })
        if missing == expected && actual == next.seq()),
        "wrong sequence gap"
    );
    prop_assert_eq!(db.get_event_bytes(TRACE_RUN, expected)?, None);
    for row in rows {
        let bytes = db
            .get_event_bytes(TRACE_RUN, row.seq())?
            .ok_or_else(|| TestCaseError::fail("lost durable row"))?;
        prop_assert_eq!(&vb_storage::journal::parse_event(&bytes)?, row);
    }
    let tail = EventSeq::new(
        u64::try_from(rows.len())?
            .checked_add(1)
            .ok_or_else(|| TestCaseError::fail("sequence overflow"))?,
    );
    prop_assert_eq!(db.get_event_bytes(TRACE_RUN, tail)?, None);
    Ok(())
}

#[test]
fn strict_restart_matrix_illegal_prefixes_never_reexecute() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || -> TestCaseResult {
        let workflow = strict_workflow()?;
        let reference_dir = tempfile::tempdir()?;
        let (full, inputs) = reference_history(reference_dir.path())?;
        let admission = full
            .get(..4)
            .ok_or_else(|| TestCaseError::fail("short history"))?
            .to_vec();
        let mut cases: Vec<(String, Rows)> = Vec::new();
        for length in [5, 6, 7, 8, 9, 12, 13, 16, 17] {
            let rows = full
                .get(..length)
                .ok_or_else(|| TestCaseError::fail("prefix length out of range"))?;
            cases.push((format!("P{length}"), rows.to_vec()));
        }
        for index in 0..full.len() {
            let mut holed = full.clone();
            holed.remove(index);
            if index == holed.len() {
                cases.push((format!("H{index}"), holed));
            } else {
                let dir = tempfile::tempdir()?;
                let db = seed_journal(dir.path(), &workflow, &inputs, &admission, &holed)?;
                check_sequence_hole(db, &holed, index)?;
            }
        }
        let mut table = String::new();
        let mut failed = Vec::new();
        for (tag, rows) in &cases {
            let dir = tempfile::tempdir()?;
            let obs = observe(dir.path(), &workflow, &inputs, &admission, rows)?;
            let appended = obs.combined.get(rows.len()..).unwrap_or_default();
            table += &format!(
                "{tag}: product={} resume={} tick={} appended=[{}]\n",
                obs.product,
                obs.resume,
                obs.tick,
                labels(appended)
            );
            for breach in violations(rows, &obs, &workflow)? {
                failed.push(format!("{tag}: {breach}"));
            }
        }
        prop_assert!(
            failed.is_empty(),
            "illegal histories re-executed or double-charged:\n{}\nper-case table:\n{}",
            failed.join("\n"),
            table
        );
        Ok(())
    })
}

#[test]
fn strict_restart_matrix_replays_succeeded_step_without_successor() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || -> TestCaseResult {
        let workflow = strict_workflow()?;
        let reference_dir = tempfile::tempdir()?;
        let (full, inputs) = reference_history(reference_dir.path())?;
        let admission = full
            .get(..4)
            .ok_or_else(|| TestCaseError::fail("short admission"))?;
        let rows = full
            .get(..7)
            .ok_or_else(|| TestCaseError::fail("short history"))?;
        prop_assert!(
            matches!(rows.last(), Some(JournalEvent::StepSucceeded { step, .. })
            if *step == StepIdx::ZERO),
            "expected success of the first step"
        );
        let mut with_marker = rows.to_vec();
        with_marker.push(JournalEvent::RunResumed {
            run: TRACE_RUN,
            seq: EventSeq::new(7),
            timestamp: vb_core::UtcTimestamp::UNIX_EPOCH,
        });
        for prefix in [rows, with_marker.as_slice()] {
            let dir = tempfile::tempdir()?;
            drop(seed_journal(
                dir.path(),
                &workflow,
                &inputs,
                admission,
                prefix,
            )?);
            assert_replayed_on_reopen(dir.path(), prefix, &full)?;
        }
        Ok(())
    })
}

#[test]
fn strict_restart_matrix_refuses_unproven_success_after_unrelated_answer() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || -> TestCaseResult {
        let reference_dir = tempfile::tempdir()?;
        let (full, inputs) = reference_history(reference_dir.path())?;
        let mut rows = full
            .get(..7)
            .ok_or_else(|| TestCaseError::fail("short history"))?
            .to_vec();
        rows.push(JournalEvent::RunAnswered {
            run: TRACE_RUN,
            seq: EventSeq::new(7),
            timestamp: vb_core::UtcTimestamp::UNIX_EPOCH,
            slot_idx: SlotIdx::ZERO,
            answer: vb_core::ConstValue::I64(0),
        });
        let dir = tempfile::tempdir()?;
        let admission = full
            .get(..4)
            .ok_or_else(|| TestCaseError::fail("short admission"))?;
        drop(seed_journal(
            dir.path(),
            &strict_workflow()?,
            &inputs,
            admission,
            &rows,
        )?);
        let db = Arc::new(FjallJournal::open(dir.path(), None)?);
        let mut runtime = strict_runtime(port(&db, None))?;
        prop_assert_eq!(
            runtime.recover_and_resume(TRACE_RUN),
            Err(RuntimeError::RecoveryCannotResume {
                reason: String::from("missing_step_successor"),
            })
        );
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        prop_assert!(matches!(
            runtime.inspect_run_state(TRACE_RUN),
            Err(RuntimeError::RunNotFound)
        ));
        prop_assert_eq!(db.events_for_run_full(TRACE_RUN)?, rows);
        Ok(())
    })
}

fn assert_replayed_on_reopen(
    path: &Path,
    rows: &[JournalEvent],
    reference: &[JournalEvent],
) -> TestCaseResult {
    let workflow = strict_workflow()?;
    let frame = replay_complete_scalar(rows, &workflow)?
        .ok_or_else(|| TestCaseError::fail("successful SetConst skipped scalar replay"))?
        .into_frame();
    prop_assert_eq!((frame.pc(), frame.executed()), (StepIdx::new(1), 1));
    {
        let db = Arc::new(FjallJournal::open(path, None)?);
        let runtime = strict_runtime(port(&db, None))?;
        let RuntimeRecoveryProduct::Resumable(product) = runtime.recover_product(TRACE_RUN)? else {
            return Err(TestCaseError::fail("successful SetConst did not resume"));
        };
        prop_assert_eq!(product.into_recover_command().frame, frame);
        runtime.recover_and_resume(TRACE_RUN)?;
        prop_assert_eq!(db.events_for_run_full(TRACE_RUN)?, rows);
    }
    let (mut runtime, db) = reopen_ticked(path, rows)?;
    let state = snapshot(&runtime, &db)?;
    prop_assert_eq!((state.pc, state.executed), (StepIdx::new(1), 2));
    prop_assert_eq!((state.slot, state.taint), (SlotValue::I64(0), Taint::Clean));
    let full = finish(&mut runtime, &db)?;
    prop_assert!(full.starts_with(rows));
    if matches!(rows.last(), Some(JournalEvent::RunResumed { .. })) {
        let suffix = full
            .get(rows.len()..)
            .ok_or_else(|| TestCaseError::fail("missing replay suffix"))?;
        let expected = reference
            .get(7..)
            .ok_or_else(|| TestCaseError::fail("short reference history"))?;
        prop_assert_eq!(labels(suffix), labels(expected));
    } else {
        prop_assert_eq!(full, reference);
    }
    Ok(())
}

#[test]
fn strict_restart_matrix_replays_ambiguous_one_step_budget_cut() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || -> TestCaseResult {
        let reference_dir = tempfile::tempdir()?;
        let reference = uninterrupted(reference_dir.path())?;
        let prefix = reference
            .full
            .get(..7)
            .ok_or_else(|| TestCaseError::fail("short first wait history"))?;
        let dir = tempfile::tempdir()?;
        let rows = {
            let db = Arc::new(FjallJournal::open(dir.path(), None)?);
            let mut runtime = Runtime::new(
                NonZeroUsize::MIN,
                ShardConfig {
                    step_budget_per_tick: 1,
                    policy: RuntimePolicy::Strict,
                    ..runtime_config()
                },
                port(&db, None),
            )?;
            submit(&db, &mut runtime)?;
            prop_assert_eq!(runtime.tick_all(), Ok(true));
            let state = runtime.inspect_run_state(TRACE_RUN)?;
            prop_assert_eq!(state.frame.pc(), StepIdx::new(1));
            prop_assert_eq!(state.frame.executed(), 1);
            db.events_for_run_full(TRACE_RUN)?
        };
        prop_assert_eq!(rows.as_slice(), prefix);
        prop_assert!(
            matches!(rows.last(), Some(JournalEvent::StepSucceeded { step, .. })
                if *step == StepIdx::ZERO),
            "one-step budget must end at SetConst success"
        );
        assert_replayed_on_reopen(dir.path(), &rows, &reference.full)
    })
}
